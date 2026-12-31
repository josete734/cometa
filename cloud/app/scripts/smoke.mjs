// End-to-end smoke test against a local `cf dev` worker with DEV_LOGIN_EMAIL.
// Usage: BASE=http://127.0.0.1:8787 node scripts/smoke.mjs
import assert from "node:assert/strict";

const base = process.env.BASE || "http://127.0.0.1:8787";
const sha256 = async (data) => {
  const buf = typeof data === "string" ? new TextEncoder().encode(data) : data;
  const digest = await crypto.subtle.digest("SHA-256", buf);
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
};
const jsonReq = async (path, opts = {}) => {
  const res = await fetch(base + path, opts);
  const text = await res.text();
  let data;
  try {
    data = JSON.parse(text);
  } catch {
    data = text;
  }
  return { status: res.status, data, headers: res.headers };
};

const health = await jsonReq("/api/health");
assert.equal(health.status, 200);
assert.equal(health.data.service, "cometa-cloud");
const healthHead = await fetch(base + "/api/health", { method: "HEAD" });
assert.equal(healthHead.status, 200);

const session0 = await jsonReq("/api/session");
assert.equal(session0.data.cloud, true);
assert.equal(session0.data.authenticated, false);
assert.ok(session0.data.providers.includes("dev"), "DEV_LOGIN_EMAIL must be configured for smoke tests");

const login = await fetch(base + "/auth/dev", { redirect: "manual" });
assert.equal(login.status, 302);
const cookie = login.headers.get("set-cookie").split(";")[0];
const H = { Cookie: cookie };
const authed = await jsonReq("/api/session", { headers: H });
assert.equal(authed.data.authenticated, true);
assert.equal(authed.data.cloud, true);

// Device authorization flow.
const start = await jsonReq("/api/device/start", {
  method: "POST",
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify({ name: "Smoke device" }),
});
assert.equal(start.status, 200);
assert.match(start.data.user_code, /^[A-Z0-9]{4}-[A-Z0-9]{4}$/);
const pollPending = await jsonReq("/api/device/poll", {
  method: "POST",
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify({ device_code: start.data.device_code }),
});
assert.equal(pollPending.data.status, "pending");
const approve = await jsonReq("/api/device/approve", {
  method: "POST",
  headers: { ...H, "Content-Type": "application/json" },
  body: JSON.stringify({ code: start.data.user_code, action: "approve" }),
});
assert.equal(approve.status, 200);
assert.equal(approve.data.approved, true);
const polled = await jsonReq("/api/device/poll", {
  method: "POST",
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify({ device_code: start.data.device_code }),
});
assert.equal(polled.data.status, "approved");
assert.ok(polled.data.token);
const AH = { Authorization: `Bearer ${polled.data.token}` };

const devices = await jsonReq("/api/devices", { headers: H });
assert.ok(devices.data.devices.some((d) => d.name === "Smoke device"));

// Manifest + single uploads.
const manifest0 = await jsonReq("/api/sync/manifest", { headers: AH });
assert.equal(manifest0.status, 200);
assert.equal(typeof manifest0.data.files, "object");
assert.equal(manifest0.data.merge_files, true);
const manifest = manifest0.data;

const index = {
  missions: [
    {
      id: "smoke-flight",
      title: "Vuelo smoke",
      source: "Neo",
      date: "18 dic 2026",
      start: Math.floor(Date.now() / 1000),
      duration_s: 120,
      distance_m: 350,
      max_alt_m: 30,
      max_speed_ms: 8,
      min_battery: 55,
      samples: 120,
      incidents: 1,
      has_gps: true,
      peak_age_ms: 120,
      peak_age_s: 5,
      files: 3,
    },
  ],
  recent_incidents: [{ mission_id: "smoke-flight", mission: "Vuelo smoke", date: "18 dic 2026", label: "Telemetría", start_s: 5 }],
};
const files = { ...manifest.files };
const putBytes = async (path, bytes, extra = {}) => {
  const sha = await sha256(bytes);
  const res = await fetch(`${base}/api/sync/file?path=${encodeURIComponent(path)}`, {
    method: "PUT",
    headers: { ...AH, ...extra, "Content-Length": String(bytes.byteLength), "X-Cometa-Sha256": sha },
    body: bytes,
  });
  const data = await res.json();
  assert.equal(res.status, 200, `PUT ${path}: ${JSON.stringify(data)}`);
  files[path] = { sha256: sha, size: bytes.byteLength };
  return data;
};
const enc = new TextEncoder();
await putBytes("index.json", enc.encode(JSON.stringify(index)));
await putBytes("m/smoke-flight.json", enc.encode(JSON.stringify({ ...index.missions[0], samples_data: [], route: [], incidents_data: [], files_data: [], videos: [] })));
await putBytes("media.json", enc.encode(JSON.stringify({ items: [], counts: { video: 0, photo: 0, sighting: 0 }, total: 0 })));
await putBytes("api/file/smoke-flight/csv", enc.encode("ts,alt_m\n0,1\n1,2\n"));
await putBytes("api/media/sighting/2026-10-12_104200/001/mini", enc.encode("fake-png-mini"));
const empty = await fetch(`${base}/api/sync/file?path=${encodeURIComponent("api/file/smoke-flight/geojson")}`, {
  method: "PUT",
  headers: { ...AH, "Content-Length": "0", "X-Cometa-Sha256": await sha256(new Uint8Array()) },
  body: new Uint8Array(),
});
assert.equal(empty.status, 200);
files["api/file/smoke-flight/geojson"] = { sha256: await sha256(new Uint8Array()), size: 0 };

const putManifest = await jsonReq("/api/sync/manifest", {
  method: "PUT",
  headers: { ...AH, "Content-Type": "application/json" },
  body: JSON.stringify({ version: 1, files }),
});
assert.equal(putManifest.status, 200, JSON.stringify(putManifest.data));
assert.ok(putManifest.data.bytes >= 17);

// A device sending only its own changed paths must preserve omitted files,
// even on a later pass with no uploads.
const csvPath = "api/file/smoke-flight/csv";
const emptyPath = "api/file/smoke-flight/geojson";
await putBytes(csvPath, enc.encode("ts,alt_m\n0,1\n1,3\n"));
for (const delta of [{ [csvPath]: files[csvPath] }, {}]) {
  const update = await jsonReq("/api/sync/manifest", {
    method: "PUT",
    headers: { ...AH, "Content-Type": "application/json" },
    body: JSON.stringify({ version: 1, files: delta }),
  });
  assert.equal(update.status, 200);
  const merged = await jsonReq("/api/sync/manifest", { headers: AH });
  assert.equal(merged.status, 200);
  assert.deepEqual(merged.data.files[csvPath], files[csvPath]);
  assert.deepEqual(merged.data.files[emptyPath], files[emptyPath]);
}

// Read-only browser endpoints.
const missions = await jsonReq("/api/missions?days=0", { headers: H });
assert.equal(missions.status, 200);
assert.ok(missions.data.missions.some((m) => m.id === "smoke-flight"));
assert.equal(missions.data.filtered.missions, missions.data.missions.length);
const detail = await jsonReq("/api/missions/smoke-flight", { headers: H });
assert.equal(detail.status, 200);
assert.equal(detail.data.id, "smoke-flight");
const media = await jsonReq("/api/media", { headers: H });
assert.equal(media.status, 200);
const csv = await fetch(`${base}/api/file/smoke-flight/csv`, { headers: { ...H, Range: "bytes=2-4" } });
assert.equal(csv.status, 206);
assert.equal(csv.headers.get("content-range"), "bytes 2-4/17");
assert.equal(await csv.text(), ",al");
const csvHead = await fetch(`${base}/api/file/smoke-flight/csv`, { method: "HEAD", headers: H });
assert.equal(csvHead.status, 200);
assert.equal(csvHead.headers.get("content-length"), "17");
const zero = await fetch(`${base}/api/file/smoke-flight/geojson`, { headers: H });
assert.equal(zero.status, 200);
assert.equal(await zero.text(), "");
const mini = await fetch(`${base}/api/media/sighting/2026-10-12_104200/001/mini`, { headers: H });
assert.equal(mini.status, 200);
assert.equal(mini.headers.get("content-type"), "image/png");
assert.equal((await fetch(`${base}/api/file/smoke-flight/csv`)).status, 401);
assert.equal((await fetch(`${base}/api/media/photo/foto-20260101-000000-001.png`, { headers: H })).status, 404);
assert.equal((await fetch(`${base}/api/missions/..%2Fsecret`, { headers: H })).status, 404);

// Cross-origin mutation is rejected.
const cross = await fetch(base + "/api/logout", {
  method: "POST",
  headers: { ...H, Origin: "https://evil.example", "Content-Type": "application/json" },
  body: "{}",
});
assert.equal(cross.status, 403);

// Live cabin roundtrip.
const ingest = await jsonReq("/api/ingest/live", {
  method: "POST",
  headers: { ...AH, "Content-Type": "application/json" },
  body: JSON.stringify({ stage: "live", method: "crsf", battery: 78, link: "good", link_age_s: 0.1, wind_ms: 3, weather: "calm", enaire: "off", enaire_label: "" }),
});
assert.equal(ingest.status, 200);
const live = await jsonReq("/api/live", { headers: H });
assert.equal(live.data.stage, "live");
assert.equal(live.data.battery, 78);
assert.equal(live.data.method, "crsf");

// Multipart quota integrity: declared size limits parts and completion.
const overStart = await jsonReq("/api/sync/multipart/start", {
  method: "POST",
  headers: { ...AH, "Content-Type": "application/json" },
  body: JSON.stringify({ path: "api/file/smoke-flight/pdf", size: 5 }),
});
assert.equal(overStart.status, 200);
const overPart = await fetch(
  `${base}/api/sync/multipart/part?path=${encodeURIComponent("api/file/smoke-flight/pdf")}&uploadId=${encodeURIComponent(overStart.data.uploadId)}&partNumber=1`,
  { method: "PUT", headers: { ...AH, "Content-Length": "6" }, body: enc.encode("123456") },
);
assert.equal(overPart.status, 413);
const partialPart = await fetch(
  `${base}/api/sync/multipart/part?path=${encodeURIComponent("api/file/smoke-flight/pdf")}&uploadId=${encodeURIComponent(overStart.data.uploadId)}&partNumber=2`,
  { method: "PUT", headers: { ...AH, "Content-Length": "4" }, body: enc.encode("1234") },
);
assert.equal(partialPart.status, 200);
const partialPartJson = await partialPart.json();
const badComplete = await jsonReq("/api/sync/multipart/complete", {
  method: "POST",
  headers: { ...AH, "Content-Type": "application/json" },
  body: JSON.stringify({
    path: "api/file/smoke-flight/pdf",
    uploadId: overStart.data.uploadId,
    size: 5,
    parts: [{ partNumber: 1, etag: "deadbeef" }, partialPartJson],
  }),
});
assert.ok(badComplete.status >= 400, `unexpected complete: ${JSON.stringify(badComplete.data)}`);
await jsonReq("/api/sync/multipart/abort", {
  method: "POST",
  headers: { ...AH, "Content-Type": "application/json" },
  body: JSON.stringify({ path: "api/file/smoke-flight/pdf", uploadId: overStart.data.uploadId }),
});

// Multipart upload (>20 MiB, two parts) and ranged read.
const part1 = new Uint8Array(20 * 1024 * 1024);
crypto.getRandomValues(part1.subarray(0, 65536));
part1.fill(7, 65536);
const part2 = enc.encode("tail");
const startMp = await jsonReq("/api/sync/multipart/start", {
  method: "POST",
  headers: { ...AH, "Content-Type": "application/json" },
  body: JSON.stringify({ path: "api/file/smoke-flight/video-clean", size: part1.length + part2.length }),
});
assert.equal(startMp.status, 200, JSON.stringify(startMp.data));
const uploadId = startMp.data.uploadId;
const upPart = async (n, bytes) => {
  const res = await jsonReq(
    `/api/sync/multipart/part?path=${encodeURIComponent("api/file/smoke-flight/video-clean")}&uploadId=${encodeURIComponent(uploadId)}&partNumber=${n}`,
    { method: "PUT", headers: { ...AH, "Content-Length": String(bytes.byteLength) }, body: bytes },
  );
  assert.equal(res.status, 200, JSON.stringify(res.data));
  return res.data;
};
const p1 = await upPart(1, part1);
const p2 = await upPart(2, part2);
const complete = await jsonReq("/api/sync/multipart/complete", {
  method: "POST",
  headers: { ...AH, "Content-Type": "application/json" },
  body: JSON.stringify({ path: "api/file/smoke-flight/video-clean", uploadId, size: part1.length + part2.length, parts: [p1, p2] }),
});
assert.equal(complete.status, 200, JSON.stringify(complete.data));
const rangeEnd = await fetch(`${base}/api/file/smoke-flight/video-clean`, {
  headers: { ...H, Range: `bytes=${part1.length - 2}-${part1.length + 3}` },
});
assert.equal(rangeEnd.status, 206);
const tail = new Uint8Array(await rangeEnd.arrayBuffer());
assert.deepEqual([...tail], [7, 7, 116, 97, 105, 108]);
const badRange = await fetch(`${base}/api/file/smoke-flight/csv`, { headers: { ...H, Range: "bytes=50-60" } });
assert.equal(badRange.status, 416);

// Delete file and verify quota decreases.
const beforeDelete = await jsonReq("/api/sync/manifest", { headers: AH });
const del = await jsonReq("/api/sync/file?path=" + encodeURIComponent("api/file/smoke-flight/video-clean"), {
  method: "DELETE",
  headers: AH,
});
assert.equal(del.status, 200);
assert.equal(del.data.deleted, true);
const afterDelete = await jsonReq("/api/sync/manifest", { headers: AH });
assert.ok(afterDelete.data.quota.used < beforeDelete.data.quota.used);
const gone = await fetch(`${base}/api/file/smoke-flight/video-clean`, { headers: H });
assert.equal(gone.status, 404);

// A deletion on the panel must survive retries, including stale catalogues.
const photo = { id:"photo:foto-20261219-130000-000.png",kind:"photo",time:5 };
const photoPath = "api/media/photo/" + photo.id.slice(6);
const shots = enc.encode(JSON.stringify({items:[photo]}));
await putBytes(photoPath,enc.encode("fixture"));
await putBytes("media.json",shots);
assert.equal((await jsonReq("/api/media?id="+encodeURIComponent(photo.id), {method:"DELETE", headers:H})).status,400);
assert.equal((await jsonReq("/api/media?id="+encodeURIComponent(photo.id), {method:"DELETE", headers:{...H,"X-Cometa-Delete":photo.id}})).status,200);
await putBytes("media.json",shots);
await putBytes(photoPath,enc.encode("stale"));
assert.equal((await jsonReq("/api/media",{headers:H})).data.total,0);
assert.equal((await fetch(base+"/"+photoPath,{headers:H})).status,404);
const next = await jsonReq("/api/devices",{headers:H});
assert.ok(next.data.devices.some(d=>d.last_sync>0));

// A newly linked desktop with no flights cannot empty a different desktop's history.
const other = await jsonReq("/api/device/start",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({name:"Second desktop"})});
await jsonReq("/api/device/approve",{method:"POST",headers:{...H,"Content-Type":"application/json"},body:JSON.stringify({code:other.data.user_code,action:"approve"})});
const otherAuth = await jsonReq("/api/device/poll",{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify({device_code:other.data.device_code})});
const authB = {Authorization:"Bearer " + otherAuth.data.token};
// Two desktops replace one file. Compare the bill with the object served by R2,
// independently of which HTTP request happens to finish first.
const used = async () => (await jsonReq("/api/sync/manifest", { headers: AH })).data.quota.used;
const baseUsage = (await used()) - files[csvPath].size;
for (const sizes of [[111, 111], [123, 80]]) {
  await Promise.all(sizes.map((size, i) => putBytes(csvPath, new Uint8Array(size), i ? authB : AH)));
  const current = await fetch(`${base}/${csvPath}`, { headers: H });
  assert.equal(current.status, 200);
  const bytes = (await current.arrayBuffer()).byteLength;
  assert.ok(sizes.includes(bytes));
  assert.equal(await used(), baseUsage + bytes);
}
await Promise.all([AH, authB].map(async (headers) => {
  const response = await jsonReq("/api/sync/file?path=" + encodeURIComponent(csvPath), { method: "DELETE", headers });
  assert.equal(response.status, 200);
}));
assert.equal(await used(), baseUsage);
// Restore it before testing the separate deletion of the whole mission.
await putBytes(csvPath, enc.encode("ts,alt_m\n0,1\n1,3\n"));
assert.equal(await used(), baseUsage + files[csvPath].size);
await putBytes("index.json", enc.encode(JSON.stringify({ missions: [] })),authB);
await Promise.all(["a","b"].map((id,i)=>putBytes("index.json",enc.encode(JSON.stringify({missions:[{...index.missions[0],id}]})),i?authB:AH)));
const list = () => jsonReq("/api/missions?days=0", { headers:H });
assert.ok((await list()).data.missions.some(m => m.id === "smoke-flight"));
const remove = await jsonReq("/api/missions/smoke-flight", {method:"DELETE", headers:{...H,"X-Cometa-Delete":"smoke-flight"}});
assert.equal(remove.status,200);
await putBytes("index.json", enc.encode(JSON.stringify(index)));
assert.deepEqual((await list()).data.missions.map(m=>m.id).sort(),["a","b"]);
assert.equal((await jsonReq("/api/missions/smoke-flight",{headers:H})).status,404);
assert.equal((await jsonReq("/api/file/smoke-flight/csv",{headers:H})).status,404);

// Account delete wipes data and session.
const account = await jsonReq("/api/account", { method: "DELETE", headers: H });
assert.equal(account.status, 200);
assert.equal((await jsonReq("/api/session", { headers: H })).data.authenticated, false);
assert.equal((await jsonReq("/api/sync/manifest", { headers: AH })).status, 401);

console.log("smoke ok:", base);
