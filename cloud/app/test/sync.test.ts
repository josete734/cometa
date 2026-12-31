import { test } from "node:test";
import assert from "node:assert/strict";
import { makeEnv } from "./fakes.ts";
import { completeMultipart, deleteFile, putFile, putManifest, startMultipart, uploadPart } from "../src/sync.ts";

const path = "api/file/abc/video-clean";

function put(url: string, bytes: Uint8Array) {
  return new Request("https://x/" + url, { method: "PUT", body: bytes, headers: { "Content-Length": String(bytes.length) } });
}
function post(body: unknown) {
  return new Request("https://x/", { method: "POST", body: JSON.stringify(body) });
}

test("a retried part is counted once", async () => {
  const { env, user } = makeEnv();
  const start = await (await startMultipart(env, user, post({ path, size: 10 }))).json() as { uploadId: string };
  const part = (n: number, len: number) =>
    uploadPart(env, user, put("", new Uint8Array(len)), new URL(`https://x/?path=${path}&uploadId=${start.uploadId}&partNumber=${n}`));
  assert.equal((await part(1, 6)).status, 200);
  assert.equal((await part(1, 6)).status, 200, "client repeats part 1 after losing the response");
  assert.equal((await part(2, 4)).status, 200);
  const done = await completeMultipart(env, user, post({ path, uploadId: start.uploadId, size: 10, parts: [{ partNumber: 1, etag: "p1" }, { partNumber: 2, etag: "p2" }] }));
  assert.equal(done.status, 200);
});

test("the first part accepts a long opaque R2 ID only for its owner and path", async () => {
  const { env, user, bucket } = makeEnv();
  const id = "part+/" + "z".repeat(345) + "==";
  const video = "api/file/" + "x".repeat(43) + "/video-clean";
  bucket.createMultipartUpload = async (key: string) => bucket.resumeMultipartUpload(key, id);
  const start = await startMultipart(env, user, post({ path: video, size: 10 }));
  assert.equal(start.status, 200);
  const { uploadId } = await start.json() as { uploadId: string };
  assert.equal(uploadId, id);
  const part = (key = video, owner = user, token = uploadId) => {
    const url = new URL("https://x/api/sync/multipart/part");
    url.search = new URLSearchParams({ path: key, uploadId: token, partNumber: "1" }).toString();
    return uploadPart(env, owner, put("", new Uint8Array(10)), url);
  };
  const reply = await part();
  assert.equal(reply.status, 200);
  assert.equal((await part(video, { ...user, id: "another" })).status, 404);
  assert.equal((await part(path)).status, 404);
  assert.equal((await part(video, user, id + "x")).status, 404);
  assert.equal((await part(video, user, "")).status, 400);
  const parts = [await reply.json()];
  const done = await completeMultipart(env, user, post({ path: video, uploadId, size: 10, parts }));
  assert.equal(done.status, 200);
  assert.equal((await bucket.head("u/u1/files/" + video))?.size, 10);
});

test("putFile without Content-Length is refused, not stored empty", async () => {
  const { env, user, bucket } = makeEnv();
  const response = await putFile(env, user, new Request("https://x/", { method: "PUT", body: new Uint8Array([1, 2, 3]) }), "m/a.json");
  assert.equal(response.status, 411);
  assert.equal(bucket.store.size, 0);
});

test("a corrupt manifest.json is rebuilt by the next sync", async () => {
  const { env, user, bucket } = makeEnv();
  await bucket.put("u/u1/manifest.json", "{not json");
  const files = { "m/a.json": { sha256: "a".repeat(64), size: 3 } };
  const body = JSON.stringify({ version: 1, files });
  const response = await putManifest(env, user, new Request("https://x/", { method: "PUT", body, headers: { "Content-Length": String(body.length) } }), "dev1");
  assert.equal(response.status, 200);
  const saved = await (await bucket.get("u/u1/manifest.json"))!.json();
  assert.deepEqual(saved.files, files);
});

test("a catalog that cannot be read is not overwritten with the delta", async () => {
  const { env, user, bucket } = makeEnv();
  const kept = JSON.stringify({ version: 1, files: { "m/a.json": { sha256: "a".repeat(64), size: 3 } } });
  await bucket.put("u/u1/manifest.json", kept);
  const get = bucket.get;
  bucket.get = async (key: string) => {
    const object = await get(key);
    const broken = async (): Promise<never> => { throw new Error("stream lost"); };
    return object && { ...object, text: broken, json: broken };
  };
  const body = JSON.stringify({ version: 1, files: { "m/b.json": { sha256: "b".repeat(64), size: 3 } } });
  const request = new Request("https://x/", { method: "PUT", body, headers: { "Content-Length": String(body.length) } });
  await assert.rejects(async () => {
    const response = await putManifest(env, user, request, "dev1");
    assert.equal(response.status, 200);
  }, /stream lost/);
  assert.equal(await (await get("u/u1/manifest.json"))!.text(), kept);
});

test("concurrent replacements and deletes account for the surviving object once", async () => {
  const { db, env, user, bucket } = makeEnv();
  const used = () => db.prepare("SELECT storage_used FROM users WHERE id='u1'").get()?.storage_used;
  const send = (size: number) => putFile(env, user, put("", new Uint8Array(size)), path);
  for (const sizes of [[100, 100], [150, 40], [75, 120, 35]]) {
    const replies = await Promise.all(sizes.map(send));
    for (const reply of replies) assert.equal(reply.status, 200);
    assert.equal(used(), (await bucket.head("u/u1/files/" + path))?.size);
  }
  await Promise.all([deleteFile(env, user, path), deleteFile(env, user, path)]);
  assert.equal(used(), 0);
  assert.equal(bucket.store.size, 0);
});

test("a legacy file is already counted, and an interrupted delete can be reconciled", async () => {
  const { db, env, user, bucket } = makeEnv();
  const key = "u/u1/files/" + path;
  await bucket.put(key, new Uint8Array(80));
  db.exec("UPDATE users SET storage_used=100 WHERE id='u1'");
  await putFile(env, user, put("", new Uint8Array(60)), path);
  const used = () => db.prepare("SELECT storage_used FROM users WHERE id='u1'").get()?.storage_used;
  assert.equal(used(), 80);
  await bucket.delete(key);
  await deleteFile(env, user, path);
  assert.equal(used(), 20);
  await deleteFile(env, user, path);
  assert.equal(used(), 20);
});

test("a delayed upload receipt cannot charge for a file already removed", async () => {
  const { db, env, user, bucket } = makeEnv();
  const write = bucket.put;
  bucket.put = async (...args) => {
    const result = await write(...args);
    await deleteFile(env, user, path);
    return result;
  };
  await putFile(env, user, put("", new Uint8Array(100)), path);
  assert.equal(db.prepare("SELECT storage_used FROM users WHERE id='u1'").get()?.storage_used, 0);
  assert.equal(bucket.store.size, 0);
});
