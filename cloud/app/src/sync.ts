import type { AppEnv, User } from "./env.ts";
import {
  GLOBAL_QUOTA_BYTES,
  MAX_FILE_BYTES,
  MAX_SINGLE_UPLOAD,
  USER_QUOTA_BYTES,
  isSafeId,
  json,
  nowS,
} from "./util.ts";

const FILE_KINDS = new Set(["json", "csv", "pdf", "geojson", "video-clean", "video-hud"]);

export function isSafeSyncPath(path: string): boolean {
  if (!path || path.length > 300 || path.includes("\\") || path.includes("\0") || path.startsWith("/")) return false;
  if (path === "index.json" || path === "media.json") return true;
  if (/^m\/[A-Za-z0-9_-]{1,160}\.json$/.test(path)) return true;
  if (/^api\/media\/photo\/foto-[0-9]{8}-[0-9]{6}-[0-9]{3}\.png$/.test(path)) return true;
  if (/^api\/media\/sighting\/[A-Za-z0-9_-]{1,80}\/[0-9]{1,12}(\/mini)?$/.test(path)) return true;
  const m = path.match(/^api\/file\/([^/]+)\/([^/]+)$/);
  return Boolean(m && isSafeId(m[1]) && FILE_KINDS.has(m[2]));
}

export function contentTypeFor(path: string): string {
  if (path.endsWith(".json") || path.endsWith("/json") || path === "index.json" || path === "media.json") return "application/json; charset=utf-8";
  if (path.startsWith("api/media/photo/") || path.startsWith("api/media/sighting/")) return "image/png";
  if (path.endsWith(".png")) return "image/png";
  if (path.endsWith("/csv")) return "text/csv; charset=utf-8";
  if (path.endsWith("/pdf")) return "application/pdf";
  if (path.endsWith("/geojson")) return "application/geo+json; charset=utf-8";
  if (path.endsWith("/video-clean") || path.endsWith("/video-hud")) return "video/mp4";
  return "application/octet-stream";
}

function fileKey(userId: string, path: string): string {
  return `u/${userId}/files/${path}`;
}

function manifestKey(userId: string): string {
  return `u/${userId}/manifest.json`;
}

async function checkQuota(env: AppEnv, userId: string, oldSize: number, newSize: number): Promise<Response | null> {
  if (newSize > MAX_FILE_BYTES) return json({ error: "file_too_large" }, 413);
  const user = await env.DB.prepare("SELECT storage_used, storage_quota FROM users WHERE id = ?")
    .bind(userId)
    .first<{ storage_used: number; storage_quota: number }>();
  if (!user) return json({ error: "unauthorized" }, 401);
  const limit = Math.min(user.storage_quota || USER_QUOTA_BYTES, USER_QUOTA_BYTES);
  const projected = Math.max(0, user.storage_used - oldSize) + newSize;
  if (projected > limit) return json({ error: "quota_exceeded", used: user.storage_used, limit }, 413);
  const total = await env.DB.prepare("SELECT COALESCE(SUM(storage_used), 0) AS total FROM users").first<{ total: number }>();
  const globalProjected = Math.max(0, Number(total?.total || 0) - oldSize) + newSize;
  if (globalProjected > GLOBAL_QUOTA_BYTES) return json({ error: "global_quota_exceeded" }, 507);
  return null;
}

// Claim the pre-existing size before touching R2. Only the first writer
// seeds a legacy object, whose size is already part of users.storage_used.
async function trackFile(env: AppEnv, userId: string, path: string, before: number) {
  await env.DB.prepare("INSERT INTO file_usage (user_id, path, bytes) VALUES (?, ?, ?) ON CONFLICT DO NOTHING")
    .bind(userId, path, before).run();
}

// A delayed completion must count the object that exists now, not its own
// upload. Compare the database revision on both sides of the R2 observation.
// Even a same-size write advances the revision to invalidate older reads.
async function reconcileFile(env: AppEnv, userId: string, path: string) {
  for (let attempt = 0; attempt < 8; attempt++) {
    const row = await env.DB.prepare("SELECT revision FROM file_usage WHERE user_id = ? AND path = ?")
      .bind(userId, path).first<{ revision: number }>();
    if (!row) return;
    const current = await env.BUCKET.head(fileKey(userId, path));
    const result = await env.DB.prepare(
      "UPDATE file_usage SET bytes = ?, revision = revision + 1 WHERE user_id = ? AND path = ? AND revision = ?"
    ).bind(current?.size ?? 0, userId, path, row.revision).run();
    if (result.meta.changes === 1) return;
  }
  throw new Error("concurrent_sync");
}

type Row = Record<string, unknown>;
type Catalog = {
  deleted?: string[];
  missions?: Row[];
  items?: Row[];
  recent_incidents?: Row[];
  files?: Record<string, { size: number; sha256: string }>;
  synced?: Record<string, number>;
  updated_at?: number;
};

function missionOf(path: string) {
  return /^m\/([\w-]+)\.json$/.exec(path)?.[1] ?? /^api\/file\/([\w-]+)\//.exec(path)?.[1];
}

function mediaOf(path:string) {
  if (path.startsWith("api/media/photo/")) return "photo:" + path.slice("api/media/photo/".length);
  if (path.startsWith("api/media/sighting/")) return "sighting:" + path.slice("api/media/sighting/".length).replace(/\/mini$/, "");
  const video = /^api\/file\/([\w-]+)\/video-(?:clean|hud)$/.exec(path);
  return video && "video:" + video[1];
}

// A partial snapshot from another machine is never a request to delete data.
export function mergeCatalog(path: string, old: Catalog, delta: Catalog, remove?: string) {
  const hidden = new Set(old.deleted ?? []);
  if (remove) hidden.add(remove);
  const deleted = [...hidden];
  if (path === "manifest.json") {
    const files = { ...old.files, ...delta.files };
    for (const key of Object.keys(files)) if (hidden.has(missionOf(key) ?? "") || hidden.has(mediaOf(key) ?? "")) delete files[key];
    return { version: 1, updated_at: nowS(), files, deleted, synced: { ...old.synced, ...delta.synced } };
  }
  const combine = (a: Row[] = [], b: Row[] = []) => {
    const rows = new Map<string, Row>();
    for (const row of [...a, ...b]) {
      if (!row || typeof row.id !== "string" || !row.id) throw new Error("bad_row");
      rows.set(row.id, row);
    }
    return [...rows.values()];
  };
  if (path === "index.json") {
    const missions = combine(old.missions, delta.missions)
      .filter((m) => !hidden.has(String(m.id)))
      .sort((a,b) => Number(b.start) - Number(a.start));
    const replaced = new Set(delta.missions?.map((m) => m.id));
    const events = [...(delta.recent_incidents ?? []), ...(old.recent_incidents ?? []).filter((e) => !replaced.has(e.mission_id))];
    const rank = new Map(missions.map((m,i) => [m.id,i]));
    const recent_incidents = events.filter((e) => rank.has(e.mission_id))
      .sort((a,b) => rank.get(a.mission_id)! - rank.get(b.mission_id)!).slice(0,6);
    return { missions, recent_incidents, deleted, generated_at: nowS() };
  }
  const items = combine(old.items, delta.items)
    .filter((m) => !hidden.has(String(m.id)))
    .filter((m) => m.kind !== "video" || !hidden.has(String(m.mission_id)))
    .map((m) => hidden.has(String(m.mission_id)) ? { ...m, mission_id: null, mission: null } : m)
    .sort((a,b) => Number(b.time) - Number(a.time));
  const counts = Object.fromEntries(["photo","sighting","video"].map((kind) =>
    [kind, items.filter((m) => m.kind === kind).length]));
  return { items, counts, total: items.length, deleted };
}

// R2 conditional writes serialize racing uploads without a process-local lock.
async function updateCatalog(env: AppEnv, user: User, path: string, delta: Catalog, remove?: string) {
  const manifest = path === "manifest.json";
  const key = manifest ? manifestKey(user.id) : fileKey(user.id, path);
  for (let attempt = 0; attempt < 6; attempt++) {
    const previous = await env.BUCKET.get(key);
    // A corrupt catalog is rebuilt from the delta: the client re-sends what is missing.
    // Reading stays outside the try: a failed read must not pass for a corrupt file.
    const text = previous ? await previous.text() : "{}";
    let old: Catalog = {};
    try { old = JSON.parse(text) as Catalog; } catch { /* rebuilt from the delta */ }
    const merged = mergeCatalog(path, old, delta, remove);
    const bytes = new TextEncoder().encode(JSON.stringify(merged));
    if (bytes.length > (manifest ? 5 * 1024 * 1024 : MAX_SINGLE_UPLOAD)) return json({error:"too_large"},413);
    if ("files" in merged && merged.files && Object.keys(merged.files).length > 20_000) return json({error:"too_large"},413);
    const before = previous?.size ?? 0;
    if (!manifest && !remove) {
      const error = await checkQuota(env, user.id, before, bytes.length);
      if (error) return error;
    }
    if (!manifest) await trackFile(env, user.id, path, before);
    const saved = await env.BUCKET.put(key, bytes, {
      onlyIf: previous ? { etagMatches: previous.etag } : { etagDoesNotMatch: "*" },
      httpMetadata: { contentType: "application/json; charset=utf-8" },
    });
    if (!saved) continue;
    if (!manifest) await reconcileFile(env, user.id, path);
    return null;
  }
  return json({ error:"concurrent_sync" },409);
}

async function removed(env: AppEnv, user: User, path: string) {
  const id = missionOf(path);
  const media = mediaOf(path);
  const prefix = "u/" + user.id + "/removed/";
  return (!!id && !!(await env.BUCKET.head(prefix + id))) || (!!media && !!(await env.BUCKET.head(prefix + media)));
}

export async function deleteMedia(env: AppEnv, user: User, id:string) {
  const name = id.slice(id.indexOf(":") + 1);
  let paths:string[];
  if (id.startsWith("photo:")) paths = ["api/media/photo/" + name];
  else if (id.startsWith("sighting:")) paths = ["api/media/sighting/" + name, "api/media/sighting/" + name + "/mini"];
  else if (id.startsWith("video:") && isSafeId(name)) paths = ["api/file/" + name + "/video-clean","api/file/" + name + "/video-hud"];
  else return json({error:"bad_id"},400);
  if (paths.some(path => !isSafeSyncPath(path) || mediaOf(path) !== id)) return json({error:"bad_id"},400);
  const marker = "u/" + user.id + "/removed/" + id;
  const obj = await env.BUCKET.get(fileKey(user.id,"media.json"));
  const catalog = await obj?.json<Catalog>();
  if (!catalog?.items?.some(item => item.id === id) && !(await env.BUCKET.head(marker))) return json({error:"not_found"},404);
  await env.BUCKET.put(marker, "");
  const error = await updateCatalog(env,user,"manifest.json",{},id);
  if (error) return error;
  for (const path of paths) {
    const response = await deleteFile(env,user,path);
    if (!response.ok) return response;
  }
  return await updateCatalog(env,user,"media.json",{},id) ?? json({ok:true});
}

export async function deleteMission(env: AppEnv, user: User, id: string) {
  if (!isSafeId(id)) return json({ error:"not_found" },404);
  const marker = 'u/' + user.id + '/removed/' + id;
  const index = await env.BUCKET.get(fileKey(user.id, "index.json"));
  const catalog = await index?.json<Catalog>();
  if (!catalog?.missions?.some((m) => m.id === id) && !(await env.BUCKET.head(marker))) {
    return json({error:"not_found"},404);
  }
  await env.BUCKET.put(marker, "");
  for (const path of ["media.json","manifest.json"]) {
    const error = await updateCatalog(env,user,path,{},id);
    if (error) return error;
  }
  for (const path of ["m/" + id + ".json", ...[...FILE_KINDS].map(kind => "api/file/" + id + "/" + kind)]) {
    const response = await deleteFile(env,user,path);
    if (!response.ok) return response;
  }
  return await updateCatalog(env,user,"index.json",{},id) ?? json({ok:true});
}

export async function getManifest(env: AppEnv, user: User): Promise<Response> {
  const obj = await env.BUCKET.get(manifestKey(user.id));
  let manifest: { version: number; files: Record<string, unknown>; updated_at: number; deleted?: string[] } = {
    version: 1,
    files: {},
    updated_at: 0,
  };
  if (obj) {
    try {
      const parsed = (await obj.json()) as Catalog & { version?: number };
      manifest = { deleted: parsed.deleted, version: parsed.version ?? 1, files: parsed.files ?? {}, updated_at: parsed.updated_at ?? 0 };
    } catch {
      /* ignore corrupt manifest */
    }
  }
  const fresh = await env.DB.prepare("SELECT storage_used, storage_quota FROM users WHERE id = ?")
    .bind(user.id)
    .first<{ storage_used: number; storage_quota: number }>();
  return json({
    ...manifest,
    merge_files: true,
    quota: { used: fresh?.storage_used ?? user.storage_used, limit: fresh?.storage_quota ?? user.storage_quota },
  });
}

export async function putManifest(env: AppEnv, user: User, request: Request, device: string): Promise<Response> {
  const length = Number(request.headers.get("Content-Length") || "0");
  if (!Number.isFinite(length) || length < 0 || length > 5 * 1024 * 1024) return json({ error: "bad_manifest" }, 413);
  const bytes = await request.arrayBuffer();
  if (bytes.byteLength > 5 * 1024 * 1024) return json({ error: "bad_manifest" }, 413);
  let body: { files?: Record<string, { sha256?: string; size?: number; contentType?: string }> };
  try {
    body = JSON.parse(new TextDecoder().decode(bytes));
  } catch {
    return json({ error: "bad_manifest" }, 400);
  }
  if (!body || typeof body !== "object" || !body.files || typeof body.files !== "object" || Array.isArray(body.files)) {
    return json({ error: "bad_manifest" }, 400);
  }
  const entries = Object.entries(body.files);
  if (entries.length > 20_000) return json({ error: "bad_manifest" }, 413);
  let total = 0;
  const files: Record<string, { sha256: string; size: number }> = {};
  for (const [path, meta] of entries) {
    if (!isSafeSyncPath(path) || !meta || typeof meta !== "object") return json({ error: "bad_manifest" }, 400);
    const size = Number(meta.size);
    const sha = String(meta.sha256 || "");
    if (!Number.isInteger(size) || size < 0 || size > MAX_FILE_BYTES || !/^[a-f0-9]{64}$/.test(sha)) {
      return json({ error: "bad_manifest" }, 400);
    }
    total += size;
    files[path] = { sha256: sha, size };
  }
  const userRow = await env.DB.prepare("SELECT storage_used, storage_quota FROM users WHERE id = ?")
    .bind(user.id)
    .first<{ storage_used: number; storage_quota: number }>();
  const limit = Math.min(userRow?.storage_quota || USER_QUOTA_BYTES, USER_QUOTA_BYTES);
  if (total > limit) return json({ error: "quota_exceeded", used: userRow?.storage_used ?? 0, limit }, 413);
  const synced = nowS();
  const error = await updateCatalog(env, user, "manifest.json", {files, synced:{[device]:synced}});
  if (error) return error;
  return json({
    ok: true,
    files: entries.length,
    bytes: total,
    used: userRow?.storage_used ?? 0,
    updated_at: synced,
  });
}

export async function putFile(env: AppEnv, user: User, request: Request, path: string): Promise<Response> {
  if (!isSafeSyncPath(path)) return json({ error: "bad_path" }, 400);
  const header = request.headers.get("Content-Length");
  const length = header === null ? NaN : Number(header); // Number(null) is 0: a missing header would store an empty file
  if (!Number.isFinite(length) || length < 0) return json({ error: "length_required" }, 411);
  if (length > MAX_SINGLE_UPLOAD) return json({ error: "too_large", max: MAX_SINGLE_UPLOAD }, 413);
  if (length > 0 && !request.body) return json({ error: "empty_body" }, 400);
  if (path === "index.json" || path === "media.json") {
    let delta: Catalog;
    try {
      delta = await request.json() as Catalog;
      if (!Array.isArray(path === "index.json" ? delta.missions : delta.items)) throw new Error();
      mergeCatalog(path, {}, delta);
    } catch { return json({error:"bad_catalog"},400); }
    return await updateCatalog(env,user,path,delta) ?? json({ok:true,path,size:length});
  }
  if (await removed(env,user,path)) return json({ok:true,deleted:true});
  const key = fileKey(user.id, path);
  const old = await env.BUCKET.head(key);
  const oldSize = old?.size ?? 0;
  const quotaError = await checkQuota(env, user.id, oldSize, length);
  if (quotaError) return quotaError;
  const sha = (request.headers.get("X-Cometa-Sha256") || "").toLowerCase().slice(0, 64);
  await trackFile(env, user.id, path, oldSize);
  let stored: R2Object;
  try {
    const body =
      length > 0 && request.body
        ? request.body.pipeThrough(new FixedLengthStream(length))
        : new Uint8Array(0);
    stored = await env.BUCKET.put(key, body, {
      httpMetadata: { contentType: contentTypeFor(path) },
      customMetadata: { sha256: /^[a-f0-9]{64}$/.test(sha) ? sha : "" },
    });
  } catch {
    return json({ error: "bad_length" }, 400);
  }
  if (stored.size !== length) {
    await env.BUCKET.delete(key);
    await reconcileFile(env, user.id, path);
    return json({ error: "bad_length" }, 400);
  }
  await reconcileFile(env, user.id, path);
  if (await removed(env,user,path)) return deleteFile(env,user,path);
  return json({ ok: true, path, size: stored.size, old_size: oldSize });
}

export async function deleteFile(env: AppEnv, user: User, path: string): Promise<Response> {
  if (!isSafeSyncPath(path)) return json({ error: "bad_path" }, 400);
  const key = fileKey(user.id, path);
  const old = await env.BUCKET.head(key);
  if (!old) {
    // A previous DELETE may have succeeded in R2 before losing its reply.
    await reconcileFile(env, user.id, path);
    return json({ ok: true, deleted: false });
  }
  await trackFile(env, user.id, path, old.size);
  await env.BUCKET.delete(key);
  await reconcileFile(env, user.id, path);
  return json({ ok: true, deleted: true, size: old.size });
}

export async function startMultipart(env: AppEnv, user: User, request: Request): Promise<Response> {
  let body: { path?: string; size?: number; contentType?: string };
  try {
    body = (await request.json()) as { path?: string; size?: number; contentType?: string };
  } catch {
    return json({ error: "bad_request" }, 400);
  }
  const path = typeof body.path === "string" ? body.path : "";
  const size = Number(body.size);
  if (!isSafeSyncPath(path) || !Number.isInteger(size) || size <= 0) return json({ error: "bad_request" }, 400);
  if (path === "index.json" || path === "media.json" || await removed(env,user,path)) return json({error:"bad_path"},400);
  if (size > MAX_FILE_BYTES) return json({ error: "file_too_large" }, 413);
  const key = fileKey(user.id, path);
  const old = await env.BUCKET.head(key);
  const quotaError = await checkQuota(env, user.id, old?.size ?? 0, size);
  if (quotaError) return quotaError;
  const upload = await env.BUCKET.createMultipartUpload(key, {
    httpMetadata: { contentType: contentTypeFor(path) },
  });
  const now = nowS();
  await env.DB.prepare("DELETE FROM multipart_uploads WHERE created_at < ?").bind(now - 86400).run();
  try {
    await env.DB.prepare(
      `INSERT INTO multipart_uploads (upload_id, user_id, path, declared_size, uploaded_bytes, created_at)
       VALUES (?, ?, ?, ?, 0, ?)`,
    )
      .bind(upload.uploadId, user.id, path, size, now)
      .run();
  } catch (e) {
    try {
      await upload.abort();
    } catch {
      /* ignore */
    }
    return json({ error: "busy" }, 503);
  }
  return json({ uploadId: upload.uploadId, key: path, part_size: MAX_SINGLE_UPLOAD });
}

export async function uploadPart(env: AppEnv, user: User, request: Request, url: URL): Promise<Response> {
  const path = url.searchParams.get("path") || "";
  const uploadId = url.searchParams.get("uploadId") || "";
  const partNumber = Number(url.searchParams.get("partNumber"));
  // R2 issues opaque IDs, including values longer than 256 characters.
  // The reservation below must match the entire ID, owner and path.
  if (!isSafeSyncPath(path) || !uploadId || !Number.isInteger(partNumber) || partNumber < 1 || partNumber > 10_000) {
    return json({ error: "bad_request" }, 400);
  }
  const length = Number(request.headers.get("Content-Length"));
  if (!Number.isFinite(length) || length <= 0 || length > MAX_SINGLE_UPLOAD) return json({ error: "bad_part_size" }, 413);
  if (!request.body) return json({ error: "empty_body" }, 400);
  const slot = await env.DB.prepare(
    "SELECT declared_size FROM multipart_uploads WHERE upload_id = ? AND user_id = ? AND path = ?",
  )
    .bind(uploadId, user.id, path)
    .first<{ declared_size: number }>();
  if (!slot) return json({ error: "bad_upload" }, 404);
  // A repeated part replaces its earlier size instead of adding to it.
  const prior = await env.DB.prepare("SELECT size FROM multipart_parts WHERE upload_id = ? AND part_number = ?")
    .bind(uploadId, partNumber)
    .first<{ size: number }>();
  const delta = length - (prior?.size ?? 0);
  const reserve = await env.DB.prepare(
    `UPDATE multipart_uploads SET uploaded_bytes = uploaded_bytes + ?1
     WHERE upload_id = ?2 AND user_id = ?3 AND path = ?4 AND uploaded_bytes + ?1 <= declared_size`,
  )
    .bind(delta, uploadId, user.id, path)
    .run();
  if (!reserve.meta.changes) return json({ error: "too_large", max: slot.declared_size }, 413);
  await env.DB.prepare(
    `INSERT INTO multipart_parts (upload_id, part_number, size) VALUES (?1, ?2, ?3)
     ON CONFLICT (upload_id, part_number) DO UPDATE SET size = ?3`,
  )
    .bind(uploadId, partNumber, length)
    .run();
  const release = async () => {
    await env.DB.prepare(
      `UPDATE multipart_uploads
       SET uploaded_bytes = CASE WHEN uploaded_bytes >= ?1 THEN uploaded_bytes - ?1 ELSE 0 END
       WHERE upload_id = ?2 AND user_id = ?3 AND path = ?4`,
    )
      .bind(delta, uploadId, user.id, path)
      .run();
    await (prior
      ? env.DB.prepare("UPDATE multipart_parts SET size = ? WHERE upload_id = ? AND part_number = ?").bind(prior.size, uploadId, partNumber)
      : env.DB.prepare("DELETE FROM multipart_parts WHERE upload_id = ? AND part_number = ?").bind(uploadId, partNumber)
    ).run();
  };
  const upload = env.BUCKET.resumeMultipartUpload(fileKey(user.id, path), uploadId);
  try {
    const body = request.body.pipeThrough(new FixedLengthStream(length));
    const part = await upload.uploadPart(partNumber, body);
    return json({ partNumber: part.partNumber, etag: part.etag });
  } catch (e) {
    await release();
    return json({ error: "part_failed", detail: String(e).slice(0, 120) }, 502);
  }
}

export async function completeMultipart(env: AppEnv, user: User, request: Request): Promise<Response> {
  let body: {
    path?: string;
    uploadId?: string;
    size?: number;
    sha256?: string;
    parts?: Array<{ partNumber?: number; etag?: string }>;
  };
  try {
    body = (await request.json()) as typeof body;
  } catch {
    return json({ error: "bad_request" }, 400);
  }
  const path = typeof body.path === "string" ? body.path : "";
  const uploadId = typeof body.uploadId === "string" ? body.uploadId : "";
  const size = Number(body.size);
  const partsRaw = Array.isArray(body.parts) ? body.parts : [];
  if (!isSafeSyncPath(path) || !uploadId || !Number.isInteger(size) || size <= 0 || size > MAX_FILE_BYTES || partsRaw.length < 1 || partsRaw.length > 10_000) {
    return json({ error: "bad_request" }, 400);
  }
  const parts: Array<{ partNumber: number; etag: string }> = [];
  for (const p of partsRaw) {
    if (!p || !Number.isInteger(p.partNumber) || typeof p.etag !== "string" || !p.etag) return json({ error: "bad_request" }, 400);
    parts.push({ partNumber: p.partNumber as number, etag: p.etag });
  }
  parts.sort((a, b) => a.partNumber - b.partNumber);
  const slot = await env.DB.prepare(
    "SELECT declared_size, uploaded_bytes FROM multipart_uploads WHERE upload_id = ? AND user_id = ? AND path = ?",
  )
    .bind(uploadId, user.id, path)
    .first<{ declared_size: number; uploaded_bytes: number }>();
  if (!slot) return json({ error: "bad_upload" }, 404);
  if (slot.declared_size !== size || slot.uploaded_bytes !== size) return json({ error: "bad_request" }, 400);
  const key = fileKey(user.id, path);
  const old = await env.BUCKET.head(key);
  const oldSize = old?.size ?? 0;
  const quotaError = await checkQuota(env, user.id, oldSize, size);
  if (quotaError) return quotaError;
  const upload = env.BUCKET.resumeMultipartUpload(key, uploadId);
  await trackFile(env, user.id, path, oldSize);
  let stored: R2Object;
  try {
    stored = await upload.complete(parts);
  } catch (e) {
    return json({ error: "complete_failed", detail: String(e).slice(0, 120) }, 502);
  }
  const actualSize = stored.size;
  const discard = async (response: Response) => {
    await env.BUCKET.delete(key);
    await reconcileFile(env, user.id, path);
    await env.DB.prepare("DELETE FROM multipart_uploads WHERE upload_id = ?").bind(uploadId).run();
    return response;
  };
  if (actualSize !== size) return discard(json({ error: "bad_length" }, 400));
  const postQuota = await checkQuota(env, user.id, oldSize, actualSize);
  if (postQuota) return discard(postQuota);
  await reconcileFile(env, user.id, path);
  if (await removed(env,user,path)) return deleteFile(env,user,path);
  await env.DB.prepare("DELETE FROM multipart_uploads WHERE upload_id = ?").bind(uploadId).run();
  return json({ ok: true, path, size: actualSize, old_size: oldSize });
}

export async function abortMultipart(env: AppEnv, user: User, request: Request): Promise<Response> {
  let body: { path?: string; uploadId?: string };
  try {
    body = (await request.json()) as { path?: string; uploadId?: string };
  } catch {
    return json({ error: "bad_request" }, 400);
  }
  if (!body.path || !isSafeSyncPath(body.path) || !body.uploadId) return json({ error: "bad_request" }, 400);
  try {
    await env.BUCKET.resumeMultipartUpload(fileKey(user.id, body.path), body.uploadId).abort();
  } catch {
    /* already gone */
  }
  await env.DB.prepare("DELETE FROM multipart_uploads WHERE upload_id = ? AND user_id = ? AND path = ?")
    .bind(body.uploadId, user.id, body.path)
    .run();
  return json({ ok: true });
}

export async function ingestLive(env: AppEnv, user: User, request: Request): Promise<Response> {
  const length = Number(request.headers.get("Content-Length") || "0");
  if (!Number.isFinite(length) || length > 8192) return json({ error: "bad_live" }, 413);
  const raw = await request.text();
  if (raw.length > 8192) return json({ error: "bad_live" }, 413);
  let body: Record<string, unknown>;
  try {
    body = JSON.parse(raw);
  } catch {
    return json({ error: "bad_live" }, 400);
  }
  if (!body || typeof body !== "object") return json({ error: "bad_live" }, 400);
  const str = (v: unknown, max = 64) => (typeof v === "string" ? v.replace(/[\u0000-\u001f]/g, "").slice(0, max) : "");
  const numOrNull = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? v : null);
  const stage = str(body.stage, 16);
  if (!stage) return json({ error: "bad_live" }, 400);
  const now = nowS();
  const live = {
    updated: now,
    stage,
    method: str(body.method, 32),
    demo: body.demo === true,
    battery: typeof body.battery === "number" && Number.isFinite(body.battery) ? Math.round(body.battery) : null,
    link: str(body.link, 16) || "off",
    link_age_s: numOrNull(body.link_age_s),
    wind_ms: typeof body.wind_ms === "number" && Number.isFinite(body.wind_ms) ? Math.round(body.wind_ms) : null,
    weather: str(body.weather, 16) || "off",
    enaire: str(body.enaire, 16) || "off",
    enaire_label: str(body.enaire_label, 120),
  };
  await env.DB.prepare(
    `INSERT INTO live (user_id, json, updated_at) VALUES (?, ?, ?)
     ON CONFLICT(user_id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at`,
  )
    .bind(user.id, JSON.stringify(live), now)
    .run();
  return json({ ok: true, updated: now });
}

export async function getLive(env: AppEnv, user: User): Promise<Response> {
  const row = await env.DB.prepare("SELECT json FROM live WHERE user_id = ?").bind(user.id).first<{ json: string }>();
  if (!row) return json({});
  try {
    return json(JSON.parse(row.json));
  } catch {
    return json({});
  }
}

export async function deleteAccountData(env: AppEnv, user: User): Promise<void> {
  const prefix = `u/${user.id}/`;
  for (let guard = 0; guard < 1000; guard++) {
    const listed = await env.BUCKET.list({ prefix, limit: 500 });
    const keys = (listed.objects || []).map((o) => o.key);
    if (!keys.length) break;
    await env.BUCKET.delete(keys);
    if (!listed.truncated) break;
  }
  await env.DB.batch([
    env.DB.prepare("DELETE FROM multipart_uploads WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM live WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM devices WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM device_flows WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM sessions WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM user_identities WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM users WHERE id = ?").bind(user.id),
  ]);
}
