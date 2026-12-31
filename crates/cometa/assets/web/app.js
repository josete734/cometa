'use strict';
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => Array.from(r.querySelectorAll(s));
const L = window.L || ((s) => s);
const LOCALE = window.COMETA_I18N ? window.COMETA_I18N.locale : 'es-ES';
const state = {
  session: null, missions: [], totals: {}, sources: [], recent: [], filter: { days: 30, q: '', source: '' },
  stored: 0, filtered: {}, detail: null, currentId: '', details: new Map(), cursor: 0, playing: false, raf: 0,
  videoHud: false,
  compareId: '', compareDetail: null,
  media: null, galleryFilter: { days: 30, source: '' }, mediaOpen: null, videoVariant: 0,
  cloud: false, providers: [], liveTimer: 0, sheet: { target: 'history', days: 30, source: '' }, renderGen: 0, mediaAt: 0, focusReturn: null,
  devices: null, conn: 'ok', lastOpener: null,
  sort: 'newest', pendingCursor: null, confirmAction: null, dialogReturn: null, sessionTimer: 0, keyPrefix: '', keyPrefixAt: 0,
};
let busyCount = 0;
let sessionEpoch = 0;
const reads = new Set();
function setBusy(delta) {
  busyCount = Math.max(0, busyCount + delta);
  const el = $('#progress'); if (!el) return;
  el.classList.toggle('hidden', busyCount === 0);
  el.setAttribute('aria-hidden', busyCount ? 'false' : 'true');
}
const initials = (name, email) => {
  const base = String(name || email || '?').trim();
  const parts = base.split(/[\s@._-]+/).filter(Boolean);
  const first = (parts[0] || '?')[0] || '?';
  const second = parts.length > 1 ? (parts[1][0] || '') : '';
  return (first + second).toUpperCase();
};
const esc = (v) => String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const attr = (v) => esc(v);
const clock = (s) => {
  if (!Number.isFinite(s) || s < 0) s = 0;
  const t = Math.round(s), h = Math.floor(t / 3600), m = Math.floor((t % 3600) / 60), sec = t % 60;
  return h ? `${h}:${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}` : `${String(m).padStart(2, '0')}:${String(sec).padStart(2, '0')}`;
};
// Figures and units never split across lines (no-break space).
const fmtDist = (m) => !Number.isFinite(m) ? '—' : m >= 1000 ? `${(m / 1000).toLocaleString(LOCALE, { maximumFractionDigits: 2, minimumFractionDigits: 2 })}\u00a0km` : `${Math.round(m)}\u00a0m`;
// The API sends distance_m 0 when a flight has no GPS track: that is "unknown", not "0 m".
const flown = (m) => (m.has_gps === false ? NaN : m.distance_m);
const fmtAlt = (v) => Number.isFinite(v) ? `${v.toLocaleString(LOCALE, { maximumFractionDigits: 1 })}\u00a0m` : '—';
const fmtSpeed = (v) => Number.isFinite(v) ? `${v.toLocaleString(LOCALE, { minimumFractionDigits: 1, maximumFractionDigits: 1 })}\u00a0m/s` : '—';
const fmtBatt = (v) => Number.isFinite(v) ? `${Math.round(v)}\u00a0%` : '—';
const fmtAge = (v) => Number.isFinite(v) ? `${Math.round(v)}\u00a0ms` : '—';
const fmtBytes = (n) => {
  n = Number(n) || 0;
  if (n >= 1073741824) return `${(n / 1073741824).toLocaleString(LOCALE, { maximumFractionDigits: 2 })} GB`;
  if (n >= 1048576) return `${(n / 1048576).toLocaleString(LOCALE, { maximumFractionDigits: 1 })} MB`;
  if (n >= 1024) return `${Math.round(n / 1024).toLocaleString(LOCALE)} KB`;
  return `${n} B`;
};
const fmtDate = (m) => {
  if (!Number.isFinite(m.start) || m.start < 946684800) return m.date || '—';
  try {
    return new Intl.DateTimeFormat(LOCALE, { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' }).format(new Date(m.start * 1000));
  } catch { return m.date || '—'; }
};
const stampFormat = new Intl.DateTimeFormat(LOCALE, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
const fmtStamp = (t) => {
  if (!Number.isFinite(t) || t < 946684800) return '—';
  try {
    return stampFormat.format(new Date(t * 1000));
  } catch { return '—'; }
};
// Accent- and case-insensitive text, for searches.
const foldText = (s) => String(s || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().trim();
// Flights have no name of their own: the app titles them with their start ("18.12.2026  17:42:12") or with their CSV file.
// flightName says it in words, for places that already show the date; flightRef is a short date, for places that do not.
// A file name chosen by the pilot is kept.
function startFromTitle(title) {
  const p = /^(\d\d)\.(\d\d)\.(20\d\d)\s+(\d\d):(\d\d)/.exec(title || '');
  if (p) return new Date(p[3], p[2] - 1, p[1], p[4], p[5]);
  const f = /^telemetria-(20\d\d)(\d\d)(\d\d)-(\d\d)(\d\d)/.exec(title || '');
  return f ? new Date(f[1], f[2] - 1, f[3], f[4], f[5]) : null;
}
const csvName = (title) => String(title || '').replace(/\.csv$/i, '');
function flightName(title) {
  const d = startFromTitle(title); if (!d) return csvName(title);
  const h = d.getHours(), w = new Intl.DateTimeFormat(LOCALE, { weekday: 'long' }).format(d), day = w[0].toUpperCase() + w.slice(1);
  if (h < 6) return L('{day} de madrugada', { day });
  if (h < 12) return L('{day} por la mañana', { day });
  return h < (LOCALE === 'es-ES' ? 20 : 18) ? L('{day} por la tarde', { day }) : L('{day} por la noche', { day });
}
const flightRef = (title) => { const d = startFromTitle(title); return d ? fmtStamp(d / 1000) : csvName(title); };
// The server looks for the date as it stores it: "18/12", "18 dic" and "Dec 18" are sent as "18.12".
const MONTHS = Array.from({ length: 12 }, (_, i) => foldText(new Intl.DateTimeFormat(LOCALE, { month: 'long' }).format(new Date(2026, i, 1))));
function dateQuery(q) {
  const p = /^(\d{1,2})(?:\/|\s+(?:de\s+)?)(\d{1,2}|[a-z]{3,})\.?(?:(?:\/|,?\s+(?:de\s+)?)(20\d\d))?$/.exec(foldText(q).replace(/^([a-z]{3,})\.?\s+(\d{1,2})\b/, '$2 $1'));
  if (!p) return q.trim();
  let d = +p[1], m = /\d/.test(p[2]) ? +p[2] : MONTHS.findIndex((x) => x.startsWith(p[2])) + 1;
  if (m > 12) [d, m] = [m, d]; // month first: "12/18"
  return m >= 1 && m <= 12 ? `${String(d).padStart(2, '0')}.${String(m).padStart(2, '0')}${p[3] ? '.' + p[3] : ''}` : q.trim();
}
const fmtDateParts = (m) => {
  if (!Number.isFinite(m.start) || m.start < 946684800) return { day: '--', mon: '', rest: m.date || '' };
  const d = new Date(m.start * 1000);
  return { day: String(d.getDate()).padStart(2, '0'), mon: new Intl.DateTimeFormat(LOCALE, { month: 'short' }).format(d).replace('.', ''), rest: `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}` };
};
let toastTimer;
function toast(message, tone = '') {
  const el = $('#toast'); if (!el) return;
  el.textContent = message; el.classList.remove('hidden', 'ok', 'warn'); if (tone) el.classList.add(tone);
  clearTimeout(toastTimer); toastTimer = setTimeout(() => el.classList.add('hidden'), 3600);
}
// ---------------------------------------------------------------------------
// Foundations (P1). Shared by every view: api errors, plural, formatting,
// incident names, and the view layer (showView / showError / keepFocus).
// ---------------------------------------------------------------------------
function apiError(kind, status, message, data) {
  const err = new Error(message); err.kind = kind; err.status = status; err.data = data; return err;
}
function setConn(next) {
  if (state.conn === next) return;
  state.conn = next; updateNetChip();
}
// api(path, {method, body, silent}) -> data. Errors carry .kind ('offline' | 'unauthorized' | 'not_found' | 'server' | 'http'),
// .status and .data. A 401 in the middle of a session shows the login ("sesión caducada"); it never fires for other errors.
async function api(path, options = {}) {
  const opts = { method: options.method || 'GET', credentials: 'same-origin', headers: { ...options.headers } };
  if (options.body !== undefined) { opts.headers['Content-Type'] = 'application/json'; opts.body = JSON.stringify(options.body); }
  const busy = !options.silent && path !== '/api/live';
  if (busy) setBusy(1);
  const epoch = sessionEpoch;
  // Bound reads, including the body. A write may have already committed,
  // so never replay it automatically on a network timeout.
  const controller = opts.method === 'GET' ? new AbortController() : null;
  let timeout;
  if (controller) {
    reads.add(controller);
    opts.signal = controller.signal;
    timeout = setTimeout(() => controller.abort(), path === '/api/live' ? 6000 : 30000);
  }
  let res, data = null;
  try {
    res = await fetch(path, opts);
    if (res.status !== 401 && res.status !== 204) {
      const type = res.headers.get('content-type') || '';
      const text = await res.text();
      if (text && type.includes('application/json')) {
        try { data = JSON.parse(text); }
        catch {
          if (res.ok) throw apiError('server', 502, 'invalid_json');
        }
      } else data = text;
    }
  } catch (e) {
    if (epoch !== sessionEpoch) throw apiError('unauthorized', 401, 'unauthorized');
    if (e.kind) { setConn('error'); throw e; }
    setConn('offline');
    throw apiError('offline', 0, navigator.onLine === false ? L('Sin conexión') : L('Error de red'));
  } finally {
    clearTimeout(timeout);
    if (controller) reads.delete(controller);
    if (busy) setBusy(-1);
  }
  if (epoch !== sessionEpoch) throw apiError('unauthorized', 401, 'unauthorized');
  if (res.status === 401) {
    if (state.session && state.session.authenticated) showLogin(null, { expired: true });
    throw apiError('unauthorized', 401, 'unauthorized');
  }
  setConn(res.status >= 500 ? 'error' : 'ok');
  if (!res.ok) {
    const kind = res.status >= 500 ? 'server' : res.status === 404 ? 'not_found' : 'http';
    throw apiError(kind, res.status, typeof data === 'string' && data ? data : ((data && data.error) || 'HTTP ' + res.status), data);
  }
  return data;
}
// Status-aware, localised explanation for an api() failure.
function errorCopy(err) {
  const kind = err && err.kind;
  if (kind === 'offline') return L('No hay conexión con el panel.');
  if (kind === 'server') return L('El servidor no pudo responder (HTTP {status}). Tus vuelos siguen a salvo; reinténtalo en un momento.', { status: err.status });
  if (kind === 'not_found') return L('No hemos encontrado lo que buscas. Puede que ya no exista.');
  if (kind === 'unauthorized') return L('Tu sesión ha caducado. Vuelve a entrar.');
  if (kind === 'http') return L('Comprueba la conexión e inténtalo de nuevo.');
  return L('Algo ha fallado. Recarga la página.');
}

// plural(n, oneES, otherES, vars): both forms are EN dictionary keys; {n} is always available.
const PLURAL = new Intl.PluralRules(LOCALE);
const plural = (n, one, other, vars) => L(PLURAL.select(Number(n)) === 'one' ? one : other, Object.assign({ n }, vars));
// Locale-aware numbers: fmtNum(v, digits) -> "1,5" in ES, "1.5" in EN. fmtClockS(s) -> "mm:ss,s". fmtRel(unix) -> "hace 3 min" / "3 min ago".
const fmtNum = (v, digits = 1) => Number.isFinite(v) ? Number(v).toLocaleString(LOCALE, { minimumFractionDigits: digits, maximumFractionDigits: digits }) : '—';
const fmtClockS = (s) => {
  const t = Math.round(Math.max(0, Number(s) || 0) * 10), m = Math.floor(t / 600), r = (t % 600) / 10;
  return `${String(m).padStart(2, '0')}:${fmtNum(r, 1).padStart(4, '0')}`;
};
const REL = (() => { try { return new Intl.RelativeTimeFormat(LOCALE, { numeric: 'auto', style: 'short' }); } catch (e) { return null; } })();
function fmtRel(ts) {
  if (!Number.isFinite(ts) || ts < 946684800 || !REL) return '—';
  const diff = Math.min(0, Math.round(ts - Date.now() / 1000)), a = Math.abs(diff);
  const out = a < 45 ? REL.format(0, 'second') : a < 3600 ? REL.format(-Math.max(1, Math.round(a / 60)), 'minute') : a < 86400 ? REL.format(-Math.round(a / 3600), 'hour') : REL.format(-Math.round(a / 86400), 'day');
  return out.replace(/\./g, '');
}

// Incident names. Servers send fixed Spanish labels; history `recent_incidents` has no code, so infer it from the label.
function incidentCode(item) {
  if (item && item.code) return String(item.code);
  const t = String((item && item.label) || '').toLowerCase();
  if (/grabador|grabaci|fotogram|descart/.test(t)) return 'recorder_drop';
  if (/antig|congelad|stale/.test(t)) return 'stale_telemetry';
  if (/sin telemetr|intervalo sin/.test(t)) return 'no_telemetry';
  if (/v[ií]deo|video/.test(t)) return 'no_video';
  return '';
}
function incidentLabel(item) {
  switch (incidentCode(item)) {
    case 'no_video': return L('Sin vídeo');
    case 'no_telemetry': return L('Sin telemetría');
    case 'stale_telemetry': return L('Telemetría congelada');
    case 'recorder_drop': return L('Grabador con pérdidas');
    default: { const raw = String((item && item.label) || ''); return raw ? L(raw) : L('Incidencia'); }
  }
}
// One distinct glyph per incident type so incidents are never colour-only. Decorative: pair with text or aria-label.
function incidentIcon(code, size = 12) {
  const paths = {
    no_video: '<rect x="1" y="3.2" width="6.6" height="5.6" rx="1"/><path d="M7.6 5.4 11 3.8v4.4L7.6 6.6"/><path d="M1 1l10 10"/>',
    no_telemetry: '<circle cx="6" cy="6" r="4.2" stroke-dasharray="2 2"/><circle cx="6" cy="6" r=".6"/>',
    stale_telemetry: '<circle cx="6" cy="6" r="4.6"/><path d="M6 3.4V6l2 1.3"/>',
    recorder_drop: '<path d="M6 1.4v6M3.6 5.4 6 7.8l2.4-2.4M2 10.4h8"/>',
  };
  const body = paths[code] || '<path d="M6 1.6 11 10.4H1z"/><path d="M6 5v2.4"/>';
  return `<svg class="inc-ico" viewBox="0 0 12 12" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${body}</svg>`;
}

// ---- View layer -----------------------------------------------------------------------------------------------
// showView({ nav, crumb: [..], title, errorTitle, loader(live) }, { focus }) -> Promise<boolean>
//   Sets nav/crumb/title BEFORE loading, drops stale runs (live() === false), renders the shared error card (with Retry)
//   when the loader throws, and moves focus to the view h1 after a route change (focus:false for partial re-renders).
// showError(err, title, retry, { back }) -> renders the standard error card inside #view.
// keepFocus(fn) re-focuses the element (by id) that had focus before fn() re-rendered; focusById(id) does the same by hand.
let viewSeq = 0;
function setDocTitle(name) {
  document.title = name ? `${name} · Cometa` : (state.cloud ? L('Cometa · Panel en la nube') : L('Cometa · Panel local'));
}
function focusById(id) {
  const el = id && document.getElementById(id);
  if (el) { try { el.focus({ preventScroll: true }); } catch (e) { /* element gone */ } }
}
async function keepFocus(fn) {
  const a = document.activeElement, id = a && a.id && $('#view') && $('#view').contains(a) ? a.id : '';
  const out = await fn();
  if (id) focusById(id);
  if (document.activeElement === document.body) focusView(); // the control used is gone (a cleared filter)
  return out;
}
function focusView() {
  const target = $('#view h1') || $('#view'); if (!target) return;
  if (target.tagName === 'H1') target.tabIndex = -1;
  try { target.focus({ preventScroll: true }); } catch (e) { /* ignore */ }
}
function showError(err, title, retry, { back = false } = {}) {
  const view = $('#view'); if (!view) return;
  const gone = !!err && err.kind === 'not_found';
  const canRetry = !!retry && !!err && (err.kind === 'offline' || err.kind === 'server' || err.status === 429);
  view.innerHTML = `${back && !gone ? `<a class="link-btn back-link" href="#/">${L('← Volver al historial')}</a>` : ''}<div class="error-card" role="alert"><span class="error-ico" aria-hidden="true">${incidentIcon('', 20)}</span><h2>${esc(title)}</h2><p class="sub">${esc(errorCopy(err))}</p>${canRetry ? `<button class="btn" id="retry-view" type="button">${L('Reintentar')}</button>` : ''}${gone ? `<a class="btn" href="#/">${L('Volver al historial')}</a>` : ''}</div>`;
  const btn = $('#retry-view'); if (!btn || !canRetry) return;
  btn.onclick = async () => {
    btn.disabled = true; btn.setAttribute('aria-busy', 'true'); btn.textContent = L('Reintentando…');
    try {
      const ok = await retry();
      if (ok === false && state.session) toast(L('Sigue sin responder. Inténtalo de nuevo en un momento.'), 'warn');
    } catch (e) {
      if (state.session && e.message !== 'unauthorized') toast(errorCopy(e), 'warn');
    } finally {
      const again = $('#retry-view');
      if (again) { again.disabled = false; again.removeAttribute('aria-busy'); again.textContent = L('Reintentar'); again.focus(); } else if (state.session) focusView();
    }
  };
}
async function showView(spec, opts = {}) {
  const seq = ++viewSeq; state.renderGen++;
  const live = () => seq === viewSeq;
  // Typing in the search box may itself open the history: never take the focus away from it.
  const refocus = () => { if (opts.focus !== false && document.activeElement !== $('#search')) focusView(); };
  const y = (history.state && history.state.y) || 0; // set only when this entry was visited before (Back, reload)
  navActive(spec.nav); setCrumb(spec.crumb); setTop(); setDocTitle(spec.title);
  if (opts.focus !== false) window.scrollTo(0, 0);
  $('#view').setAttribute('aria-busy', 'true');
  try { if (await spec.loader(live) === false) return false; } catch (e) {
    if (!live() || (e && e.message === 'unauthorized')) return false;
    showError(e, spec.errorTitle || L('No se pudo cargar la vista'), () => showView(spec, { focus: false }), { back: !!spec.back });
    refocus();
    return false;
  } finally { if (live()) $('#view').removeAttribute('aria-busy'); }
  if (live()) { refocus(); if (y) window.scrollTo(0, y); }
  return live();
}
function applyBrand() {
  $$('.brand-sub').forEach((el) => { el.textContent = state.cloud ? 'Cometapp Cloud' : L('panel local'); });
  document.title = state.cloud ? L('Cometa · Panel en la nube') : L('Cometa · Panel local');
}
function applyLoginArt() {
  const cloud = !!state.cloud;
  const a = $('#art-a'), b = $('#art-b'), lead = $('#art-lead'), steps = $('#art-steps');
  if (!a || !b || !lead || !steps) return;
  if (cloud) {
    a.textContent = L('Tu vuelo sigue');
    b.innerHTML = `<em>${L('en tierra.')}</em>`;
    lead.textContent = L('Una cuenta privada para abrir la bitácora desde cualquier navegador. La nube copia y muestra: no vuela, no graba y no cambia ajustes.');
    steps.innerHTML = `<li><span class="num">01</span><div><b>${L('Entra')}</b><span>${L('Google o GitHub con el mismo correo verificado.')}</span></div></li><li><span class="num">02</span><div><b>${L('Vincula')}</b><span>${L('Código de 8 caracteres desde Ajustes › Panel web y nube.')}</span></div></li><li><span class="num">03</span><div><b>${L('Revisa')}</b><span>${L('Historial, vuelo, galería y cabina en vivo. Solo lectura.')}</span></div></li>`;
  } else {
    a.textContent = L('Tu panel,');
    b.innerHTML = `<em>${L('en tu red.')}</em>`;
    lead.textContent = L('Solo lectura, sin cuenta y sin Internet. Empareja este dispositivo con el código que muestra Cometa y consulta tus vuelos desde el móvil o el ordenador.');
    steps.innerHTML = `<li><span class="num">01</span><div><b>${L('Activa')}</b><span>${L('En Ajustes › Panel web y nube, enciende el panel y elige quién puede entrar.')}</span></div></li><li><span class="num">02</span><div><b>${L('Empareja')}</b><span>${L('Escribe el código de 6 dígitos o escanea el QR.')}</span></div></li><li><span class="num">03</span><div><b>${L('Revisa')}</b><span>${L('Historial, vuelo, galería y cabina en vivo. Solo lectura.')}</span></div></li>`;
  }
}
function invalidateLibrary() {
  listSeq++;
  state.details.clear();
  detailPending.clear();
  state.media = state.allMissions = state.compareDetail = null;
  state.mediaAt = state.allMissionsAt = state.compareOffset = state.compareTotal = 0;
  mediaPending = null;
}

function resetPanel() {
  closeOverview(); overviewId = ''; overviewTime = 0;
  sessionEpoch++;
  for (const controller of reads) controller.abort();
  reads.clear();
  state.session = null;
  viewSeq++; state.renderGen++;
  // Every overlay goes away together, without handing focus back into the hidden #app.
  state.focusReturn = state.sheet.focusReturn = state.dialogReturn = state.lastOpener = null;
  closeModal(); closeFilterSheet(); openDrawer(false);
  closeDialog($('#confirm-modal')); closeDialog($('#shortcuts-modal'));
  stopLive(); releaseFlight(); invalidateLibrary();
  if (galleryIO) galleryIO.disconnect();
  state.devices = state.detail = state.mediaOpen = state.pendingCursor = null;
  state.currentId = state.compareId = listKey = '';
  state.cursor = state.stored = 0;
  state.missions = []; state.recent = []; state.sources = [];
  state.sheet.days = DEFAULT_DAYS; state.sheet.source = '';
  state.videoVariant = 0; state.videoHud = false;
  state.totals = {}; state.filtered = {};
  state.filter = { days: DEFAULT_DAYS, q: '', source: '' };
  state.galleryFilter = { ...state.filter };
  galleryKind = 'all'; reviewWeak = false;
  const search = $('#search');
  if (search) { clearTimeout(search._timer); search.value = ''; }
  const view = $('#view');
  if (view) { view.replaceChildren(); view.removeAttribute('aria-busy'); }
  $('#media-live')?.replaceChildren();
  $('#confirm-desc')?.replaceChildren();
}

function showLogin(session, opts = {}) {
  if (session && (session.cloud || session.scope === 'cloud')) state.cloud = true;
  if (session && Array.isArray(session.providers)) state.providers = session.providers;
  resetPanel();
  $('#login').classList.remove('is-down'); $('#login-down').classList.add('hidden');
  const login = $('#login'); if (login) login.setAttribute('aria-labelledby', state.cloud ? 'cloud-title' : 'login-title');
  $('#app').classList.add('hidden'); $('#login').classList.remove('hidden');
  const form = $('#login-form'); const cloud = $('#cloud-login');
  if (cloud) cloud.classList.toggle('hidden', !state.cloud);
  if (form) form.classList.toggle('hidden', !!state.cloud);
  applyBrand();
  applyLoginArt();
  if (state.cloud) {
    const next = encodeURIComponent(location.pathname + location.search + location.hash || '/');
    const providers = state.providers;
    const gh = $('#login-github'); if (gh) { gh.classList.toggle('hidden', !providers.includes('github')); gh.href = `/auth/github?next=${next}`; }
    const go = $('#login-google'); if (go) { go.classList.toggle('hidden', !providers.includes('google')); go.href = `/auth/google?next=${next}`; }
    const dev = $('#login-dev'); if (dev) { dev.classList.toggle('hidden', !providers.includes('dev')); dev.href = `/auth/dev?next=${next}`; }
    const err = $('#cloud-error'); if (err) err.textContent = opts.expired ? L('Tu sesión ha caducado. Vuelve a entrar.') : (providers.length ? '' : L('El inicio de sesión aún no está disponible.'));
    const first = [gh, go, dev].find((el) => el && !el.classList.contains('hidden'));
    if (first) requestAnimationFrame(() => { try { first.focus(); } catch (e) {} });
    return;
  }
  setLoginError(opts.expired ? L('Tu sesión ha caducado. Vuelve a entrar.') : '');
  const pair = new URLSearchParams(location.search).get('pair');
  const input = $('#pair-code');
  if (pair && /^[0-9]{6}$/.test(pair) && input) input.value = `${pair.slice(0, 3)} ${pair.slice(3)}`;
  if (input) requestAnimationFrame(() => { try { input.focus(); } catch (e) {} });
}
// The panel itself did not answer (not a 401): no login form can work, so say so and offer a retry that runs boot again.
function showPanelDown(err) {
  resetPanel();
  const login = $('#login'), down = $('#login-down');
  login.setAttribute('aria-labelledby', 'down-title');
  login.classList.add('is-down'); login.classList.remove('hidden');
  $('#app').classList.add('hidden'); $('#login-form').classList.add('hidden'); $('#cloud-login').classList.add('hidden'); down.classList.remove('hidden');
  $('#down-text').textContent = errorCopy(err);
  const btn = $('#down-retry'); btn.disabled = false; btn.removeAttribute('aria-busy'); btn.textContent = L('Reintentar');
  btn.onclick = () => { btn.disabled = true; btn.setAttribute('aria-busy', 'true'); btn.textContent = L('Reintentando…'); boot(); };
  document.title = L('Cometa · Panel no disponible');
  requestAnimationFrame(() => { try { $('#down-title').focus(); } catch (e) {} });
}
function openDialog(el, preferred) {
  if (!el) return;
  state.dialogReturn = document.activeElement;
  el.classList.remove('hidden');
  const target = preferred || el.querySelector('button:not([disabled]), a[href], input:not([disabled]), [tabindex]:not([tabindex="-1"])');
  if (target) requestAnimationFrame(() => { try { target.focus(); } catch (e) {} });
}
function closeDialog(el) {
  if (!el) return;
  const wasOpen = !el.classList.contains('hidden');
  el.classList.add('hidden');
  if (el.id === 'confirm-modal') { state.confirmAction = null; const ci = $('#confirm-input'); if (ci) ci.value = ''; }
  const opener = state.dialogReturn;
  if (wasOpen && opener) requestAnimationFrame(() => { if (opener.isConnected) opener.focus({ preventScroll: true }); });
  state.dialogReturn = null;
}
function confirmDialog({ title, message, confirmLabel = L('Confirmar'), danger = true, onConfirm, requireText = '' }) {
  const wrap = $('#confirm-modal'); if (!wrap) return;
  const ok = $('#confirm-ok'), cancel = $('#confirm-cancel');
  const inputWrap = $('#confirm-input-wrap'), input = $('#confirm-input'), label = $('#confirm-label');
  $('#confirm-title').textContent = title;
  $('#confirm-desc').textContent = message;
  ok.textContent = confirmLabel;
  ok.classList.toggle('danger', !!danger);
  ok.classList.toggle('primary', !danger);
  const need = requireText ? String(requireText).trim().toUpperCase() : '';
  if (inputWrap && input && label) {
    inputWrap.classList.toggle('hidden', !need);
    if (need) { label.textContent = L('Escribe {need} para confirmar', { need }); input.placeholder = need; input.value = ''; }
    input.oninput = () => { ok.disabled = !!need && input.value.trim().toUpperCase() !== need; };
  }
  wrap.removeAttribute('aria-busy');
  input.disabled = false;
  ok.disabled = !!need; cancel.disabled = false;
  state.confirmAction = onConfirm;
  openDialog(wrap, need ? input : cancel);
  ok.onclick = async () => {
    if (!state.confirmAction || ok.disabled || (need && input.value.trim().toUpperCase() !== need)) return;
    const action = state.confirmAction;
    wrap.setAttribute('aria-busy', 'true');
    input.disabled = true;
    ok.disabled = true; cancel.disabled = true;
    try {
      await action();
      if (state.confirmAction === action) closeDialog(wrap);
    } catch (e) {
      if (e.message !== 'unauthorized') toast(navigator.onLine === false ? L('Sin conexión') : L('No se pudo completar la operación'), 'warn');
    } finally {
      if (state.confirmAction === action || !state.confirmAction) {
        wrap.removeAttribute('aria-busy');
        input.disabled = false;
        ok.disabled = !!need && input.value.trim().toUpperCase() !== need;
        cancel.disabled = false;
      }
    }
  };
  cancel.onclick = () => closeDialog(wrap);
}

function dismissConfirm() {
  const dialog = $('#confirm-modal');
  if (!dialog.hasAttribute('aria-busy')) closeDialog(dialog);
}
function logoutNow() {
  api('/api/logout', { method: 'POST', body: {} }).then(() => location.reload()).catch(() => toast(L('No se pudo desconectar'), 'warn'));
}
function deleteAccountNow() {
  confirmDialog({
    title: L('Eliminar cuenta'),
    message: L('Se borrarán tu cuenta, tus identidades, dispositivos, sesiones y todos los vuelos sincronizados en la nube. Esta acción no se puede deshacer. La copia local y el panel local no se tocan.'),
    confirmLabel: L('Eliminar cuenta'),
    danger: true,
    requireText: L('ELIMINAR'),
    onConfirm: async () => { await api('/api/account', { method: 'DELETE', body: {} }); location.reload(); },
  });
}
function openShortcuts() { openDialog($('#shortcuts-modal'), $('#shortcuts-close')); }
function closeShortcuts() { closeDialog($('#shortcuts-modal')); }
const DEFAULT_DAYS = 30;
// Active (non-default) filters only: range when it is not the default, source, and search text (history only).
function activeFilters(target) {
  const f = target === 'gallery' ? state.galleryFilter : state.filter, out = [];
  if (f.days !== DEFAULT_DAYS) out.push({ key: 'days', label: f.days ? L('Últimos {n} días', { n: f.days }) : L('Todo el historial') });
  if (f.source) out.push({ key: 'source', label: f.source });
  const q = target === 'gallery' ? (f.q || '') : f.q;
  if (target === 'gallery' && reviewWeak) out.push({ key: 'review', label: L('Cerca del umbral') });
  if (q.trim()) out.push({ key: 'q', label: `“${q.trim()}”` });
  return out;
}
function filterChips(target) {
  const chips = activeFilters(target).map((c) => `<button type="button" class="chip-filter" data-fclear="${attr(c.key)}" aria-label="${attr(L('Quitar filtro: {name}', { name: c.label }))}"><b>${esc(c.label)}</b><svg viewBox="0 0 10 10" width="9" height="9" aria-hidden="true" focusable="false"><path d="M1.5 1.5l7 7M8.5 1.5l-7 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/></svg></button>`);
  return chips.length ? `<div class="filter-chips">${chips.join('')}<button type="button" class="link-btn clear-filters" data-fclear="all">${L('Limpiar filtros')}</button></div>` : '';
}
function resetFilters(target, days = DEFAULT_DAYS) {
  if (target === 'gallery') { reviewWeak = false; galleryKind = 'all'; state.galleryFilter.days = days; state.galleryFilter.source = ''; state.galleryFilter.q = ''; syncSearch(); return; }
  state.filter.days = days; state.filter.source = ''; state.filter.q = '';
  const s = $('#search'); if (s) s.value = '';
  updateSearchClear();
}
function bindFilterChips(root, target) {
  $$('[data-fclear]', root).forEach((b) => b.onclick = () => {
    const what = b.dataset.fclear;
    const f = target === 'gallery' ? state.galleryFilter : state.filter;
    if (what === 'all') resetFilters(target);
    else if (what === 'q') { f.q = ''; syncSearch(); }
    else if (what === 'days') f.days = DEFAULT_DAYS;
    else if (what === 'source') f.source = '';
    else if (what === 'review') { reviewWeak = false; galleryKind = 'all'; }
    if (target === 'gallery') renderGallery(true); else refreshHistory();
  });
}
// The sidebar search box belongs to the view you are on: gallery text in the gallery, history text anywhere else.
function syncSearch() {
  const s = $('#search'); if (!s) return;
  const gal = location.hash.startsWith('#/galeria');
  s.value = (gal ? state.galleryFilter.q : state.filter.q) || '';
  const label = gal ? L('Buscar en la galería') : L('Buscar misión');
  s.placeholder = gal ? L('Buscar en la galería…') : L('Buscar: 18 dic, ELRS'); s.setAttribute('aria-label', label);
  const v = $('#view'); if (v) v.classList.remove('quiet');
  updateSearchClear();
}
function updateSearchClear() {
  const s = $('#search'), c = $('#search-clear'), k = $('.search-kbd');
  if (!s || !c) return;
  const has = !!s.value;
  c.classList.toggle('hidden', !has);
  if (k) k.classList.toggle('hidden', has);
}
// state.sort is a SORT_DIR key; a leading '-' reverses it. Flights without that figure always go last.
const SORT_DIR = { newest: 'descending', duration: 'descending', distance: 'descending', altitude: 'descending', battery: 'ascending' };
const SORT_VALUE = { newest: (m) => m.start, duration: (m) => m.duration_s, distance: flown, altitude: (m) => m.max_alt_m, battery: (m) => m.min_battery };
const sortKey = () => state.sort.replace('-', '');
const sortDir = () => ((SORT_DIR[sortKey()] === 'ascending') !== state.sort.startsWith('-') ? 'ascending' : 'descending');
function sortedMissions() {
  const val = SORT_VALUE[sortKey()], sign = sortDir() === 'ascending' ? 1 : -1;
  return state.missions.slice().sort((a, b) => {
    const x = val(a), y = val(b), fx = Number.isFinite(x), fy = Number.isFinite(y);
    return fx && fy ? (x - y) * sign : fy - fx;
  });
}
function dailyActivity(days = 14) {
  const now = new Date();
  const buckets = [];
  for (let i = days - 1; i >= 0; i--) {
    const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() - i);
    buckets.push({ date: d, key: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`, count: 0 });
  }
  const byKey = new Map(buckets.map((b) => [b.key, b]));
  for (const m of state.missions) {
    if (!Number.isFinite(m.start) || m.start < 946684800) continue;
    const d = new Date(m.start * 1000);
    const key = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    const b = byKey.get(key); if (b) b.count += 1;
  }
  const max = buckets.reduce((acc, b) => Math.max(acc, b.count), 0);
  return { buckets, max };
}
function dateShort(d) {
  try { return new Intl.DateTimeFormat(LOCALE, { day: 'numeric', month: 'short' }).format(d).replace('.', ''); } catch (e) { return ''; }
}
function showApp() { applyBrand(); $('#login').classList.add('hidden'); $('#app').classList.remove('hidden'); }
// ---- Sidebar identity (one block) + session actions -----------------------------------------------------------
const ICON = {
  cloud: '<path d="M7 18a4.2 4.2 0 0 1-.6-8.36A5.6 5.6 0 0 1 17.2 8.8 3.6 3.6 0 0 1 17.4 18z"/>',
  host: '<rect x="3" y="4" width="18" height="12" rx="1.5"/><path d="M8 20h8M12 16v4"/>',
  off: '<path d="M3 3l18 18"/><path d="M5.6 9.6A12 12 0 0 1 12 8c1.6 0 3 .3 4.4.8M8.8 13a6 6 0 0 1 3.2-1M12 17h.01"/>',
  alert: '<path d="M12 3.5 22 20H2z"/><path d="M12 10v4.5M12 17.4v.1"/>',
  check: '<path d="M4.5 12.5 10 18 19.5 6.5"/>',
  lock: '<rect x="5" y="11" width="14" height="9" rx="1.5"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
};
const icon = (name, size = 14) => `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${ICON[name] || ''}</svg>`;
function sessionCard() {
  const s = state.session || {}; const local = !!s.local; const cloud = !!s.cloud;
  const host = location.host || '127.0.0.1';
  const user = s.user || {};
  const top = $('#device-card');
  if (top) {
    const name = cloud ? (user.name || user.email || L('Cuenta en la nube')) : (local ? L('Este equipo') : (s.device || L('Dispositivo de la red')));
    const sub = cloud ? (user.name && user.email ? user.email : '') : host;
    let quota = '';
    const q = s.quota;
    if (cloud && q && Number(q.limit) > 0) {
      const used = Number(q.used) || 0, limit = Number(q.limit) || 0;
      const pct = Math.max(0, Math.min(100, Math.round(used / limit * 100)));
      const pctLabel = used > 0 && pct === 0 ? '<1' : String(pct);
      quota = `<div class="quota ${pct >= 90 ? 'warn' : ''}"><div class="quota-bar" role="presentation"><i data-w="${pct || (used > 0 ? 1 : 0)}"></i></div><span>${L('{used} de {limit} · {pct} %', { used: fmtBytes(used), limit: fmtBytes(limit), pct: pctLabel })}</span></div>`;
    }
    top.innerHTML = `<a class="id-block" href="#/cuenta" aria-label="${attr(L('Ver cuenta') + ': ' + name)}"><span class="avatar" aria-hidden="true">${cloud ? esc(initials(user.name, user.email)) : icon('host', 16)}</span><span class="id-text"><b>${esc(name)}</b>${sub ? `<span class="scope">${esc(sub)}</span>` : ''}</span></a>${quota}`;
    applyBars(top);
  }
  const el = $('#session-card'); if (!el) return;
  if (local) { el.innerHTML = `<span class="low">${L('Sesión local')} · ${L('Solo lectura')}</span>`; return; }
  el.innerHTML = `<button class="link-btn" id="logout-btn" type="button">${cloud ? L('Cerrar sesión') : L('Desconectar')}</button>`;
  const b = $('#logout-btn'); if (b) b.onclick = logoutNow;
}
// Devices (cloud only; the local server has no /api/devices). Feeds the top-bar chip and the first-run plate.
async function refreshDevices() {
  if (!state.cloud) return null;
  try {
    const data = await api('/api/devices', { silent: true });
    state.devices = Array.isArray(data && data.devices) ? data.devices : [];
  } catch (e) { /* the chip falls back to "Nube" */ }
  updateNetChip();
  return state.devices;
}
async function refreshSession(silent = true) {
  try {
    const session = await api('/api/session', { silent });
    if (!session.authenticated) { showLogin(session, { expired: true }); return; }
    if (state.session?.user?.id && state.session.user.id !== session.user?.id) {
      resetPanel();
      location.reload();
      return;
    }
    state.session = session;
    state.cloud = !!(session.cloud || session.scope === 'cloud');
    state.providers = Array.isArray(session.providers) ? session.providers : [];
    sessionCard();
    if (state.cloud) await refreshDevices(); else updateNetChip();
  } catch (e) { /* sesión caducada o sin red: el siguiente api() decide */ }
}
// Debounced (focus + visibilitychange fire together): at most one refresh per 5 s.
let sessionAt = 0;
function refreshSessionSoon() {
  if (!state.cloud || !state.session || !state.session.authenticated || document.hidden) return;
  if (Date.now() - sessionAt < 5000) return;
  sessionAt = Date.now(); refreshSession();
}
// The overview reads only the selected mission. Never let a slow response
// replace another selection or resurrect data after navigation or logout.
let overview = null, overviewSeq = 0, overviewId = '', overviewTime = 0;
function closeOverview() {
  overviewSeq++;
  overview?.destroy();
  overview = null;
}
function onOverview() { return location.hash === '#/resumen'; }

async function previewMission() {
  closeOverview();
  const seq = overviewSeq, select = $('#overview-flight'), host = $('#overview-view');
  if (!select || !host) return;
  const id = select.value;
  if (id !== overviewId) { overviewId = id; overviewTime = 0; }
  host.innerHTML = `<div class="empty" role="status">${L('Cargando…')}</div>`;
  const live = () => seq === overviewSeq && host.isConnected && onOverview();
  try {
    const detail = await fetchDetail(id, { silent:true });
    if (!live()) return;
    const rows = detail?.samples_data;
    if (!Array.isArray(rows) || rows.length < 2 || !(rows.at(-1).t > 0) ||
        !rows.some(r => [r.alt, r.age, r.batt, r.speed].some(Number.isFinite) || (Number.isFinite(r.lat) && Number.isFinite(r.lon)))) {
      host.innerHTML = `<div class="empty">${L('Sin datos de telemetría en este vuelo')} · <a class="link-btn" href="#/vuelo/${encodeURIComponent(id)}">${L('Abrir vuelo')}</a></div>`;
      return;
    }
    overview = CometaReview.mount(host, rows, {
      start:overviewTime, onTime: t => { overviewTime = t; },
      open: t => { location.hash = '#/vuelo/' + encodeURIComponent(id) + '?t=' + t.toFixed(3); },
    });
  } catch (e) {
    if (!live() || e.message === 'unauthorized') return;
    host.innerHTML = `<div class="empty" role="alert">${L('No se pudo cargar la misión')} <button class="btn" type="button">${L('Reintentar')}</button></div>`;
    $('button',host).onclick = previewMission;
  }
}
function renderOverview() {
  state.renderGen++;
  closeOverview();
  stopPlay();
  navActive('history'); setCrumb([L('Historial'), L('Análisis')]); setTop();
  const view = $('#view'), rows = state.missions;
  const choices = rows.map(m => `<option value="${attr(m.id)}"${m.id === overviewId ? ' selected' : ''}>${esc(flightName(m.title))} · ${esc(fmtDate(m))} · ${esc(m.source)}</option>`).join('');
  const head = `<div class="overview-head">
    <h1 class="sr-only">${L('Resumen del vuelo')}</h1>
    ${choices ? `<select id="overview-flight" aria-label="${attr(L('Seleccionar vuelo'))}">${choices}</select>` : ''}
    ${daysSeg('overview-days', state.filter.days)}${filtersButton(activeFilters('history').length)}
    <a class="btn primary" href="#/">${L('Ver historial')}</a>
  </div>${filterChips('history')}`;
  view.innerHTML = head + '<div class="overview-live rail"><div id="live-card" class="hidden"></div></div>' +
    (choices ? `<div class="flight-review" id="overview-view"></div>
      <div class="overview-total"><span>${L('Resumen de los vuelos visibles')}</span>
      ${historyKpis().partial ? `<a href="#/">${L('Ver más vuelos')} →</a>` : ''}</div>${kpiStrip()}` : filterEmptyHtml());
  bindFilterChips(view, 'history');
  $$('#overview-days button').forEach(b => b.onclick = () => { state.filter.days = +b.dataset.days; refreshHistory(); });
  $('#open-filters').onclick = () => openFilterSheet('history');
  startLive();
  if (choices) {
    $('#overview-flight').onchange = previewMission;
    return previewMission();
  }
  $('#clear-history-filters').onclick = () => { resetFilters('history', 0); refreshHistory(); };
}

function onHistoryRoute() { return onOverview() || location.hash === '#/' || !location.hash || location.hash === '#'; }
// renderHistoryView() paints history or the first-run plate; refreshHistory() reloads the list first and keeps focus.
function renderHistoryView(quiet) {
  if (!state.missions.length && !state.stored) { closeOverview(); return renderFirstRun(); }
  return onOverview() ? renderOverview() : renderHistory(quiet);
}
async function refreshHistory() {
  try {
    await keepFocus(async () => { if (await loadList() && onHistoryRoute()) await renderHistoryView(true); });
  } catch (e) { if (e.message !== 'unauthorized') toast(L('No se pudo filtrar el historial'), 'warn'); }
}
function renderSources() {
  const el = $('#sources'); if (!el) return;
  const keep = document.activeElement && el.contains(document.activeElement) ? document.activeElement.dataset.source : null;
  const active = state.filter.source;
  el.hidden = !state.sources.length;
  el.innerHTML = state.sources.length ? `<div class="nav-group" id="sources-label">${L('Fuentes')}</div><div class="source-list" role="group" aria-labelledby="sources-label">` + state.sources.map((s) =>
    `<button type="button" class="source-row ${active === s.name ? 'active' : ''}" data-source="${attr(s.name)}" aria-pressed="${active === s.name}"><span>${esc(s.name)}</span><span class="count">${esc(s.count)}</span></button>`).join('') + '</div>' : '';
  $$('.source-row', el).forEach((row) => {
    if (keep !== null && row.dataset.source === keep) row.focus({ preventScroll: true });
    row.addEventListener('click', () => {
      state.filter.source = state.filter.source === row.dataset.source ? '' : row.dataset.source;
      openDrawer(false);
      if (!onHistoryRoute()) { location.hash = '#/'; return; }
      refreshHistory();
    });
  });
}
function navActive(key) {
  $$('[data-nav]').forEach((a) => {
    const on = a.dataset.nav === key;
    a.classList.toggle('active', on);
    if (on) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current');
  });
}
// Flight and Gallery stay navigable with no missions, but look muted (visual hint only).
function syncNavMuted() {
  const muted = state.stored === 0 && !state.missions.length;
  $$('[data-nav="flight"], [data-nav="gallery"]').forEach((a) => a.classList.toggle('is-muted', muted));
}
function setCrumb(parts) {
  $('#crumb').innerHTML = parts.map((p, i) => i === parts.length - 1 ? `<b>${esc(p)}</b>` : `${esc(p)} <span class="low">/</span>`).join(' ');
}
// ---- Top bar: read-only badge + connection chip (text + icon, never colour only) -----------------------------
function netStatus() {
  if (navigator.onLine === false || state.conn === 'offline') return { cls: 'offline', ico: 'off', text: L('Sin conexión') };
  if (state.conn === 'error') return { cls: 'error', ico: 'alert', text: state.cloud ? L('Error de nube') : L('Error local') };
  if (state.cloud) {
    if (!Array.isArray(state.devices)) return { cls: 'cloud', ico: 'cloud', text: L('Nube') };
    const seen = Math.max(0, ...state.devices.map((d) => Number(d.last_seen) || 0));
    return { cls: seen ? 'cloud' : 'idle', ico: 'cloud', text: seen ? L('Equipo visto {when}', { when: fmtRel(seen) }) : L('Sin equipo vinculado') };
  }
  return { cls: 'local', ico: 'host', text: location.host || '127.0.0.1' };
}
function updateNetChip() {
  const el = $('#net-chip'); if (!el) return;
  const st = netStatus();
  el.className = `chip net ${st.cls}`;
  el.innerHTML = `${icon(st.ico, 13)}<span>${esc(st.text)}</span>`;
}
function setTop() {
  $('#top-actions').innerHTML = `<span class="chip solo" title="${attr(L('Este panel nunca controla el dron'))}">${icon('lock', 13)}<span>${state.cloud ? L('Nube') : L('Solo lectura')}</span></span><span class="chip net" id="net-chip" role="status"></span>`;
  updateNetChip();
}
// loadList() -> true when applied, false when a newer request superseded it (the latest filter always wins).
// loadList({ append: true }) fetches the next page (offset = flights already loaded) and adds it; any other call starts again at offset 0.
let listSeq = 0, listKey = '';
async function loadList(opts = {}) {
  const seq = ++listSeq, key = JSON.stringify(state.filter);
  const append = !!opts.append && key === listKey; // a filter changed since the last page: start again instead of mixing
  const p = new URLSearchParams(); p.set('days', String(state.filter.days)); p.set('limit', '200'); if (append) p.set('offset', String(state.missions.length)); if (state.filter.q.trim()) p.set('q', dateQuery(state.filter.q)); if (state.filter.source) p.set('source', state.filter.source);
  let data;
  try { data = await api('/api/missions?' + p.toString()); } catch (e) { if (seq !== listSeq) return false; throw e; }
  if (seq !== listSeq) return false;
  const page = data.missions || [];
  if (append) { const have = new Set(state.missions.map((m) => m.id)); state.missions = state.missions.concat(page.filter((m) => !have.has(m.id))); } else state.missions = page;
  // A flight that gained its video or report since it was cached must be fetched again.
  for (const m of state.missions) { const c = state.details.get(m.id); if (c && (c.files !== m.files || c.samples !== m.samples || c.incidents !== m.incidents)) state.details.delete(m.id); }
  listKey = key;
  state.totals = data.totals || {}; state.filtered = data.filtered || data.totals || {}; state.stored = Number.isFinite(data.stored) ? data.stored : (state.totals.missions || state.missions.length); state.sources = data.sources || []; state.recent = data.recent_incidents || [];
  renderSources(); sessionCard(); syncNavMuted();
  return true;
}
// fetchDetail(id[, {silent}]) with a bounded LRU (16 details) and de-duplicated in-flight requests.
const DETAIL_MAX = 16, detailPending = new Map();
async function fetchDetail(id, opts = {}) {
  if (!id) return null;
  if (state.details.has(id)) { const hit = state.details.get(id); state.details.delete(id); state.details.set(id, hit); return hit; }
  if (detailPending.has(id)) return detailPending.get(id);
  const req = api('/api/missions/' + encodeURIComponent(id), { silent: !!opts.silent }).then((d) => {
    if (detailPending.get(id) !== req) return d;
    state.details.set(id, d);
    while (state.details.size > DETAIL_MAX) state.details.delete(state.details.keys().next().value);
    return d;
  }).finally(() => {
    if (detailPending.get(id) === req) detailPending.delete(id);
  });
  detailPending.set(id, req);
  return req;
}
// Barras dinámicas por CSSOM (la CSP no permite atributos style en el HTML).
function applyBars(root = document) {
  $$('[data-w]', root).forEach((el) => { el.style.width = `${Math.max(0, Math.min(100, Number(el.dataset.w) || 0))}%`; });
  $$('[data-h]', root).forEach((el) => { el.style.height = `${Math.max(0, Math.min(100, Number(el.dataset.h) || 0))}%`; });
}

function projectRoutes(routeLists, w = 800, h = 400) {
  const pts = [];
  for (const list of routeLists) for (const line of list || []) for (const p of line) if (Array.isArray(p) && p.length === 2) pts.push(p);
  if (!pts.length) return null;
  let minLat = Infinity, maxLat = -Infinity, minLon = Infinity, maxLon = -Infinity;
  for (const [lat, lon] of pts) { if (lat < minLat) minLat = lat; if (lat > maxLat) maxLat = lat; if (lon < minLon) minLon = lon; if (lon > maxLon) maxLon = lon; }
  const midLat = (minLat + maxLat) / 2, cos = Math.cos(midLat * Math.PI / 180);
  const spanX = Math.max((maxLon - minLon) * cos, 1e-6), spanY = Math.max(maxLat - minLat, 1e-6);
  const pad = 0.16, scale = Math.min(w * (1 - pad * 2) / spanX, h * (1 - pad * 2) / spanY);
  const cx = (minLon + maxLon) / 2, cy = (minLat + maxLat) / 2;
  const proj = ([lat, lon]) => [w / 2 + (lon - cx) * cos * scale, h / 2 - (lat - cy) * scale];
  const bounds = [minLat, maxLat, minLon, maxLon];
  return { proj, pts, bounds };
}
// ---- Flight map (P2b) ----------------------------------------------------------------------------------------
// Tile-free (CSP, offline): a metric grid anchored at the take-off point, fit to bounds, scale bar = one grid cell, north arrow,
// take-off/landing pins, red incident segments, media markers and an optional metric colouring of the route (28 quantised
// buckets on one orange ramp). The SVG viewBox is the box size in CSS px, so text is real size. It is rebuilt only when the
// box changes size or the colour mode changes (buildMap); cursor moves only translate the dot (paintCursor).
const MAP_M = 111320; // metres per degree of latitude
const MAP_PAD = { l: 40, r: 40, t: 58, b: 50 };
const MAP_BUCKETS = 28;
const MAP_STEPS = [5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000, 50000];
const MAP_RAMP = [[162, 62, 30], [255, 90, 42], [255, 227, 214]];
const MAP_COLORS = Array.from({ length: MAP_BUCKETS }, (_, i) => {
  const f = (i + 0.5) / MAP_BUCKETS * (MAP_RAMP.length - 1), a = Math.min(MAP_RAMP.length - 2, Math.floor(f)), u = f - a;
  return `#${MAP_RAMP[a].map((c, k) => Math.round(c + (MAP_RAMP[a + 1][k] - c) * u).toString(16).padStart(2, '0')).join('')}`;
});
const MAP_MODES = ['route', 'alt', 'speed', 'batt'];
const MAPM = new WeakMap();
// Positions of a detail in local metres (x east, y north) from its first fix; cached with the detail.
function mapModel(d) {
  let mm = MAPM.get(d); if (mm) return mm;
  const pts = (d.samples_data || []).filter((r) => Number.isFinite(r.lat) && Number.isFinite(r.lon));
  const timed = pts.length > 1;
  if (!pts.length) for (const line of d.route || []) for (const p of line) if (Array.isArray(p) && p.length === 2) pts.push({ lat: p[0], lon: p[1] });
  const n = pts.length; mm = { pts, n, timed };
  if (n) {
    let a = Infinity, b = -Infinity; for (const p of pts) { if (p.lat < a) a = p.lat; if (p.lat > b) b = p.lat; }
    mm.lat0 = pts[0].lat; mm.lon0 = pts[0].lon; mm.cos = Math.cos((a + b) / 2 * Math.PI / 180);
    mm.X = new Float64Array(n); mm.Y = new Float64Array(n);
    let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
    for (let i = 0; i < n; i++) {
      const x = (pts[i].lon - mm.lon0) * mm.cos * MAP_M, y = (pts[i].lat - mm.lat0) * MAP_M; mm.X[i] = x; mm.Y[i] = y;
      if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
    }
    Object.assign(mm, { x0, x1, y0, y1 });
  }
  MAPM.set(d, mm); return mm;
}
function mapView(mm, w, h) {
  const uw = Math.max(40, w - MAP_PAD.l - MAP_PAD.r), uh = Math.max(40, h - MAP_PAD.t - MAP_PAD.b);
  const k = Math.min(uw / Math.max(mm.x1 - mm.x0, 30), uh / Math.max(mm.y1 - mm.y0, 30)); // px per metre
  const ox = MAP_PAD.l + uw / 2 - (mm.x0 + mm.x1) / 2 * k, oy = MAP_PAD.t + uh / 2 + (mm.y0 + mm.y1) / 2 * k;
  return {
    w, h, k, ox, oy, px: (x) => ox + x * k, py: (y) => oy - y * k,
    proj: (lat, lon) => [ox + (lon - mm.lon0) * mm.cos * MAP_M * k, oy - (lat - mm.lat0) * MAP_M * k],
  };
}
// Keeps a point only when it moved >= 0.8 px from the last kept one (a 20 000-sample route becomes a few hundred points).
function mapDecimate(mm, v) {
  const ks = []; let lx = -1e9, ly = -1e9, lt = -1e9;
  for (let i = 0; i < mm.n; i++) {
    const x = v.px(mm.X[i]), y = v.py(mm.Y[i]), t = mm.timed ? mm.pts[i].t : i, brk = mm.timed && t - lt > GAP_S;
    lt = t;
    if (brk || i === 0 || i === mm.n - 1 || (x - lx) * (x - lx) + (y - ly) * (y - ly) >= 0.64) { ks.push({ x, y, i, b: brk }); lx = x; ly = y; }
  }
  return ks;
}
function mapGrid(v) {
  const want = 46 / v.k; let sp = MAP_STEPS[MAP_STEPS.length - 1];
  for (const s of MAP_STEPS) if (s >= want) { sp = s; break; }
  let minor = '', major = '';
  for (let i = Math.ceil(-v.ox / v.k / sp), e = Math.floor((v.w - v.ox) / v.k / sp); i <= e; i++) {
    const seg = `M${v.px(i * sp).toFixed(1)} 0V${v.h}`; if (i % 5 === 0) major += seg; else minor += seg;
  }
  for (let j = Math.ceil((v.oy - v.h) / v.k / sp), e = Math.floor(v.oy / v.k / sp); j <= e; j++) {
    const seg = `M0 ${v.py(j * sp).toFixed(1)}H${v.w}`; if (j % 5 === 0) major += seg; else minor += seg;
  }
  return { sp, minor, major };
}
// Small flight glyphs on a 12 px grid (decorative: always next to text).
const FI = {
  takeoff: '<path d="M2 10h8M6 8V2.4M3.4 5 6 2.4 8.6 5"/>',
  landing: '<path d="M2 10h8M6 2v5.6M3.4 5.4 6 8l2.6-2.6"/>',
  photo: '<rect x="1.2" y="3.2" width="9.6" height="6.6" rx="1"/><circle cx="6" cy="6.5" r="1.7"/><path d="M4.2 3.2 4.8 2h2.4l.6 1.2"/>',
  sighting: '<circle cx="6" cy="6" r="4.2"/><circle cx="6" cy="6" r="1.3"/><path d="M6 .6v1.8M6 9.6v1.8M.6 6h1.8M9.6 6h1.8"/>',
  gap: '<path d="M1 6h2.4M8.6 6H11"/><path d="M5 3.6 7 8.4"/>',
  copy: '<rect x="3.6" y="3.6" width="6.8" height="7" rx="1"/><path d="M8.4 3.6V2.6a1 1 0 0 0-1-1H2.6a1 1 0 0 0-1 1v5.8a1 1 0 0 0 1 1h1"/>',
  down: '<path d="M6 1.6v6.6M3.2 5.6 6 8.4l2.8-2.8M2 10.4h8"/>',
  caret: '<path d="M2.6 4.4 6 7.8l3.4-3.4"/>',
  go: '<path d="M2 6h7.6M6.4 2.8 9.6 6l-3.2 3.2"/>',
  pin: '<path d="M6 11s3.6-3.4 3.6-6.2A3.6 3.6 0 0 0 2.4 4.8C2.4 7.6 6 11 6 11z"/><circle cx="6" cy="4.8" r="1.2"/>',
};
const flIcon = (k, size = 14) => `<svg class="fi" viewBox="0 0 12 12" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">${FI[k]}</svg>`;

// Free-space search for a text box beside a point: the candidate with the fewest route crossings that stays inside the map and off
// every box already taken (labels, markers, scale, north arrow). Returns the offset from the point and whether it is clean.
function mapPlace(v, dense, taken, x, y, w, h, gap) {
  const cand = [[gap, -h / 2], [-gap - w, -h / 2], [-w / 2, -gap - h], [-w / 2, gap], [gap, -gap - h], [-gap - w, -gap - h], [gap, gap], [-gap - w, gap]];
  let best = null;
  for (const [dx, dy] of cand) {
    const x0 = x + dx, y0 = y + dy; let cost = 0;
    if (x0 < 3 || y0 < 3 || x0 + w > v.w - 3 || y0 + h > v.h - 3) cost += 1000;
    for (const r of taken) if (x0 < r[0] + r[2] && x0 + w > r[0] && y0 < r[1] + r[3] && y0 + h > r[1]) { cost += 1000; break; }
    if (cost < 1000) for (const p of dense) if (p[0] > x0 - 3 && p[0] < x0 + w + 3 && p[1] > y0 - 3 && p[1] < y0 + h + 3) cost++;
    if (!best || cost < best.cost) best = { dx, dy, cost };
  }
  return best;
}
// Callout shown on hover/focus of a pin: icon + text in a small plate, kept inside the box.
function mapCallout(v, x, y, text, iconHtml, put) {
  const wt = Math.ceil(text.length * 6.7) + (iconHtml ? 30 : 14), ht = 22;
  let dx = Math.max(4, Math.min(v.w - wt - 4, x - (x > v.w * 0.55 ? wt - 10 : 10))) - x, dy = y > 64 ? -ht - 12 : 14;
  if (put) [dx, dy] = put(wt, ht);
  return `<g class="mp-call" transform="translate(${dx.toFixed(1)} ${dy})"><rect width="${wt}" height="${ht}" rx="3"/>${iconHtml ? `<g transform="translate(6 5)">${iconHtml}</g>` : ''}<text x="${iconHtml ? 24 : 7}" y="15">${esc(text)}</text></g>`;
}
function mapMode(mm, m) {
  const l = FL.mapMode;
  return l !== 'route' && mm.timed && m.lanes[l] && m.lanes[l].count > 1 && m.lanes[l].max > m.lanes[l].min ? l : 'route';
}
function buildMap(force) {
  const box = $('#map-wrap'), host = $('#map-canvas'), d = FL.d; if (!box || !host || !d) return;
  const mm = mapModel(d); if (!mm.n) return;
  const w = Math.round(box.clientWidth), h = Math.round(box.clientHeight); if (w < 80 || h < 80) return;
  const old = FL.map;
  if (!force && old && old.d === d && Math.abs(old.w - w) < 3 && Math.abs(old.h - h) < 3) return;
  const m = FL.m, v = mapView(mm, w, h), ks = mapDecimate(mm, v), grid = mapGrid(v), mode = mapMode(mm, m);
  const draw = FL.drawn !== d.id && !(window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches);
  FL.drawn = d.id;
  const P = (x, y) => `${x.toFixed(1)} ${y.toFixed(1)}`;
  const posAt = (t) => { const s = sampleAt(d, t); return s && Number.isFinite(s.lat) && Number.isFinite(s.lon) ? v.proj(s.lat, s.lon) : null; };
  let rd = ''; for (const p of ks) rd += `${p.b || !rd ? 'M' : 'L'}${P(p.x, p.y)}`;
  // Route: one orange path, or quantised buckets coloured by the chosen metric.
  let route = `<path class="mp-case" d="${rd}"/>`;
  if (mode === 'route') route += `<path class="mp-route${draw ? ' mp-draw' : ''}" d="${rd}" pathLength="1"/>`;
  else {
    const ls = m.lanes[mode], buckets = new Array(MAP_BUCKETS + 1).fill(''); let cur = -1;
    for (let j = 1; j < ks.length; j++) {
      const a = ks[j - 1], b = ks[j]; if (b.b) { cur = -1; continue; }
      const va = mm.pts[a.i][mode], vb = mm.pts[b.i][mode], fa = Number.isFinite(va), fb = Number.isFinite(vb);
      const k = !fa && !fb ? MAP_BUCKETS : Math.max(0, Math.min(MAP_BUCKETS - 1, Math.floor(((fa && fb ? (va + vb) / 2 : fa ? va : vb) - ls.min) / (ls.max - ls.min) * MAP_BUCKETS)));
      buckets[k] += `${k === cur ? '' : `M${P(a.x, a.y)}`}L${P(b.x, b.y)}`; cur = k;
    }
    route += buckets.map((bd, k) => (bd ? `<path class="mp-seg" stroke="${k === MAP_BUCKETS ? '#6a6a6a' : MAP_COLORS[k]}" d="${bd}"/>` : '')).join('');
  }
  // Labels and callouts go to the free side of their point: away from the route, the other labels and the map furniture.
  const ev = (k) => m.events.find((e) => e.kind === k);
  const first = ks[0], last = ks[ks.length - 1], tk = ev('takeoff'), ld = ev('landing');
  const ps = (tk && mm.timed && posAt(tk.t)) || [first.x, first.y], pl = (ld && mm.timed && posAt(ld.t)) || [last.x, last.y];
  const dense = [];
  for (let j = 0; j < ks.length; j++) {
    const a = ks[j - 1], b = ks[j];
    if (!a || b.b) { dense.push([b.x, b.y]); continue; }
    for (let q = 1, n = Math.max(1, Math.ceil(Math.hypot(b.x - a.x, b.y - a.y) / 4)); q <= n; q++) dense.push([a.x + (b.x - a.x) * q / n, a.y + (b.y - a.y) * q / n]);
  }
  const bx = (p, r) => [p[0] - r, p[1] - r, 2 * r, 2 * r], bw = grid.sp * v.k, sy = h - 18;
  const taken = [[w - 44, 18, 32, 42], [8, sy - 30, Math.max(bw, 44) + 16, 34], bx(ps, 9), bx(pl, 9)];
  if (mode !== 'route') taken.push([8, 8, 280, 34]);
  const incAt = m.incs.map((e) => (mm.timed ? posAt(e.a) : null)), mediaAt = (FL.media || []).slice(0, 40).map((it) => posAt(it.t));
  for (const p of incAt) if (p) taken.push(bx(p, 10));
  for (const p of mediaAt) if (p) taken.push(bx(p, 7));
  const put = (p) => (wt, ht) => { const r = mapPlace(v, dense, taken, p[0], p[1], wt, ht, 12); return [r.dx, r.dy]; };
  // Despegue first (always drawn); Aterrizaje only when a free spot exists, the story list has it anyway.
  const lab = (p, text, must) => {
    const wt = Math.ceil(text.length * 6.7), r = mapPlace(v, dense, taken, p[0], p[1], wt, 14, 15); // 15: clear of the cursor ring
    if (r.cost >= 1000 && !must) return '';
    const x0 = p[0] + r.dx, y0 = p[1] + r.dy; taken.push([x0, y0, wt, 14]);
    return `<text class="mp-t mp-lab" x="${x0.toFixed(1)}" y="${(y0 + 11).toFixed(1)}">${esc(text)}</text>`;
  };
  const pins = `<circle class="mp-start" cx="${ps[0].toFixed(1)}" cy="${ps[1].toFixed(1)}" r="5.5"/>${lab(ps, tk ? L('Despegue') : L('Inicio'), true)}`
    + `<rect class="mp-end" x="${(pl[0] - 5).toFixed(1)}" y="${(pl[1] - 5).toFixed(1)}" width="10" height="10"/>${lab(pl, ld ? L('Aterrizaje') : m.trunc ? L('Último dato') : L('Fin'), false)}`;
  // Incident segments on the route (red) and focusable pins at their start.
  let incSeg = '', incPins = '';
  m.incs.forEach((e, ei) => {
    const pa = incAt[ei]; if (!pa) return;
    const range = e.a === e.b ? fclock(e.a) : `${fclock(e.a)}–${fclock(e.b)}`;
    if (e.b > e.a) {
      const pb = posAt(e.b); let sd = `M${P(pa[0], pa[1])}`;
      for (const p of ks) { const t = mm.pts[p.i].t; if (t > e.a && t < e.b) sd += `L${P(p.x, p.y)}`; }
      if (pb) sd += `L${P(pb[0], pb[1])}`;
      incSeg += `<path class="mp-inc" d="${sd}"/>`;
    }
    incPins += `<g class="mp-pin" role="button" tabindex="0" data-t="${e.a}" aria-label="${attr(L('{label}, {range}. Ir a este instante', { label: e.label, range }))}" transform="translate(${P(pa[0], pa[1])})"><circle class="mp-hit" r="14"/><path class="mp-diamond" d="M0-6.5 6.5 0 0 6.5-6.5 0z"/><circle class="mp-ring" r="11"/>${mapCallout(v, pa[0], pa[1], `${e.label} · ${range}`, incidentIcon(e.code, 12), put(pa))}</g>`;
  });
  // Media captured during this mission: focusable like the incident pins, Enter or Space moves the cursor there.
  const mediaPins = (FL.media || []).slice(0, 40).map((it, mi) => {
    const p = mediaAt[mi]; if (!p) return '';
    const label = it.item.kind === 'photo' ? L('Foto') : L('Avistamiento');
    return `<g class="mp-pin mp-media" role="button" tabindex="0" data-t="${it.t}" aria-label="${attr(L('{label}, {range}. Ir a este instante', { label, range: fclock(it.t) }))}" transform="translate(${P(p[0], p[1])})"><circle class="mp-hit" r="12"/><circle class="mp-mdot" r="4.2"/><circle class="mp-ring" r="9"/>${mapCallout(v, p[0], p[1], `${label} · ${fclock(it.t)}`, flIcon(it.item.kind === 'photo' ? 'photo' : 'sighting', 12), put(p))}</g>`;
  }).join('');
  // Scale bar = exactly one grid cell; north arrow fixed top right.
  const scale = `<g class="mp-scale"><path d="M16 ${sy - 5}V${sy}H${(16 + bw).toFixed(1)}V${sy - 5}"/><text class="mp-t" x="16" y="${sy - 9}">${grid.sp < 1000 ? `${grid.sp} m` : `${grid.sp / 1000} km`}</text></g>`;
  const north = `<g class="mp-north" transform="translate(${w - 28} 40)"><path d="M0-10 5 6 0 2.6-5 6z"/><text class="mp-t" y="-14" text-anchor="middle">N</text></g>`;
  const dist = Number.isFinite(d.distance_m) ? L('Recorrido del vuelo: {dist}, del despegue al aterrizaje. Mapa sin teselas, norte arriba.', { dist: fmtDist(d.distance_m) }) : L('Recorrido del vuelo, del despegue al aterrizaje. Mapa sin teselas, norte arriba.');
  const alt = m.incs.length ? `${dist} ${plural(m.incs.length, '{n} incidencia marcada en la ruta.', '{n} incidencias marcadas en la ruta.')}` : dist;
  host.innerHTML = `<svg class="map-svg" id="map-svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="group" aria-label="${attr(alt)}" focusable="false">
    <g aria-hidden="true"><path class="mp-gm" d="${grid.minor}"/><path class="mp-gM" d="${grid.major}"/>${route}${incSeg}${pins}${north}${scale}</g>
    ${mediaPins}${incPins}
    <g id="mission-map-cursor" class="map-cur" aria-hidden="true"><circle class="cur-pulse" r="10"/><circle r="10" fill="none" stroke="#000" stroke-width="5"/><circle r="10" fill="none" stroke="#9ccbff" stroke-width="2.2"/><circle r="4.5" fill="#f7f6f2"/></g>
  </svg>`;
  const key = $('#map-key');
  if (key) {
    if (mode === 'route') { key.classList.add('hidden'); key.innerHTML = ''; } else {
      const ls = m.lanes[mode], def = laneDefs().find((x) => x.key === mode);
      key.classList.remove('hidden');
      key.innerHTML = `<span class="mk-n">${def.name}</span><span class="mk-v">${def.fmt(ls.min)}</span><svg class="mk-bar" viewBox="0 0 ${MAP_BUCKETS} 1" preserveAspectRatio="none" aria-hidden="true" focusable="false">${MAP_COLORS.map((c, i) => `<rect x="${i}" width="1.05" height="1" fill="${c}"/>`).join('')}</svg><span class="mk-v">${def.fmt(ls.max)}</span>`;
    }
  }
  FL.map = { d, w, h, mm, v, ks, mode };
  if (FL.n) FL.n.mapG = $$('g[id$="-cursor"]', box);
  box.classList.toggle('is-playing', !!state.playing);
  if (FL.n) paintCursor();
}
// Nearest route sample (in screen px) to a pointer position; only inside a 44 px reach so empty space never moves the cursor.
function mapNearest(ev) {
  const mv = FL.map, svg = $('#map-svg'); if (!mv || !svg || !mv.mm.timed) return null;
  const r = svg.getBoundingClientRect(); if (!r.width) return null;
  const x = (ev.clientX - r.left) * (mv.w / r.width), y = (ev.clientY - r.top) * (mv.h / r.height);
  let best = -1, bd = 44 * 44;
  for (let j = 0; j < mv.ks.length; j++) { const p = mv.ks[j], dd = (p.x - x) * (p.x - x) + (p.y - y) * (p.y - y); if (dd < bd) { bd = dd; best = j; } }
  return best < 0 ? null : mv.mm.pts[mv.ks[best].i].t;
}
function sampleAt(detail, t) {
  const rows = detail.samples_data || []; if (!rows.length) return null;
  let lo = 0, hi = rows.length - 1;
  while (lo < hi) { const mid = (lo + hi + 1) >> 1; if (rows[mid].t <= t) lo = mid; else hi = mid - 1; }
  let a = rows[lo], b = rows[lo + 1];
  if (!a) return rows[Math.max(0, Math.min(rows.length - 1, lo))];
  if (b && b.t - a.t <= 5 && b.t > a.t) {
    const f = Math.max(0, Math.min(1, (t - a.t) / (b.t - a.t)));
    const mix = (x, y) => x !== undefined && y !== undefined ? x + (y - x) * f : (f < .5 ? x : y);
    return { t, lat: mix(a.lat, b.lat), lon: mix(a.lon, b.lon), alt: mix(a.alt, b.alt), batt: mix(a.batt, b.batt), speed: mix(a.speed, b.speed), age: mix(a.age, b.age) };
  }
  return a;
}
// ---- Flight view core (P2a) ----------------------------------------------------------------------------------
// Per-detail derived data, built once and cached with the detail (WeakMap): time base, real sampling rate, per-lane
// extents, take-off/landing, incidents, and min/max decimated paths (about 2 points per CSS pixel of the chart).
// Cursor moves never touch any of it: they only move overlays (see paintCursor).
const FLIGHT_M = new WeakMap();
const LANE_KEYS = ['alt', 'speed', 'batt', 'age'];
const GAP_S = 5; // a hole longer than this in the samples breaks the trace
function laneDefs() {
  return [
    { key: 'alt', name: L('Altitud'), unit: 'm', fmt: fmtAlt, stat: 'max', cmp: true },
    { key: 'speed', name: L('Velocidad'), unit: 'm/s', fmt: fmtSpeed, stat: 'max', cmp: true },
    { key: 'batt', name: L('Batería'), unit: '%', fmt: fmtBatt, stat: 'min', cmp: true },
    { key: 'age', name: L('Antigüedad de telemetría'), unit: 'ms', fmt: fmtAge, stat: 'max', cmp: false },
  ];
}
function flightModel(d) {
  let m = FLIGHT_M.get(d); if (m) return m;
  const rows = d.samples_data || [], n = rows.length;
  const first = n ? Number(rows[0].t) || 0 : 0, last = n ? Number(rows[n - 1].t) || 0 : 0;
  m = { rows, n, first, last, dur: Math.max(Number(d.duration_s) || 0, last, 0), hz: null, lanes: {}, events: [], incs: [], paths: new Map() };
  // The server caps the rows it sends but reports the full duration and count: data that ends clearly before the end is cut, not landed.
  m.trunc = n > 0 && Number(d.samples) > n && m.dur - last > Math.max(5, m.dur * 0.02);
  // Real rate from the data, snapped to the rates the recorders use; unknown when the data does not agree with any of them.
  if (n > 1 && last > first) {
    const r = (n - 1) / (last - first); let best = 1;
    for (const c of [0.5, 1, 2, 5, 10]) if (Math.abs(c - r) < Math.abs(best - r)) best = c;
    if (Math.abs(best - r) / best <= 0.25) m.hz = best;
  }
  for (const key of LANE_KEYS) {
    let mn = Infinity, mx = -Infinity, tMin = 0, tMax = 0, count = 0;
    for (let i = 0; i < n; i++) {
      const v = rows[i][key]; if (typeof v !== 'number' || !Number.isFinite(v)) continue;
      count++; if (v < mn) { mn = v; tMin = rows[i].t; } if (v > mx) { mx = v; tMax = rows[i].t; }
    }
    m.lanes[key] = { count, min: count ? mn : 0, max: count ? mx : 0, tMin, tMax };
  }
  // Take-off and landing are only derivable from a real altitude profile.
  const alt = m.lanes.alt;
  if (alt.count > 3 && alt.max >= 3) {
    const thr = Math.max(1, alt.max * 0.1); let up = -1, down = -1;
    for (let i = 0; i < n; i++) if (rows[i].alt >= thr) { if (up < 0) up = i; down = i; }
    if (up >= 0 && rows[down].t - rows[up].t > 2) { m.events.push({ kind: 'takeoff', t: rows[up].t }); if (!m.trunc) m.events.push({ kind: 'landing', t: rows[down].t }); }
  }
  // Real first/last battery and holes in the samples (deterministic, straight from the data).
  m.battEnds = null; m.gaps = [];
  for (let i = 0; i < n; i++) if (Number.isFinite(rows[i].batt)) { m.battEnds = { first: rows[i].batt, last: rows[i].batt }; break; }
  if (m.battEnds) for (let i = n - 1; i >= 0; i--) if (Number.isFinite(rows[i].batt)) { m.battEnds.last = rows[i].batt; break; }
  for (let i = 1; i < n; i++) if (rows[i].t - rows[i - 1].t > GAP_S) m.gaps.push({ a: rows[i - 1].t, b: rows[i].t });
  m.incs = (d.incidents_data || []).map((e) => {
    const a = Math.max(0, Number(e.start_s) || 0), b = Math.max(a, Number(e.end_s) || 0), code = incidentCode(e);
    return { code, label: incidentLabel(e), a, b };
  });
  FLIGHT_M.set(d, m); return m;
}
// Real sampling rate for texts: "2 Hz", or null when the samples do not give a trustworthy one.
function samplesLine(d) {
  const m = flightModel(d), n = Number(d.samples) || m.n;
  if (!n) return L('sin telemetría');
  const base = plural(n, '{n} muestra', '{n} muestras', { n: n.toLocaleString(LOCALE) });
  return m.hz ? `${base} · ${L('{hz} Hz', { hz: fmtNum(m.hz, m.hz % 1 ? 1 : 0) })}` : base;
}
function niceStep(x) {
  const p = Math.pow(10, Math.floor(Math.log10(x))), f = x / p;
  return (f <= 1 ? 1 : f <= 2 ? 2 : f <= 2.5 ? 2.5 : f <= 5 ? 5 : 10) * p;
}
// Y scale of a lane, clamped to what is physically possible: battery 0-100, everything else starts at 0 (age >= 0).
function laneScale(key, mn, mx) {
  let lo, hi;
  if (key === 'batt') { const pad = Math.max(2, (mx - mn) * 0.15); lo = Math.max(0, mn - pad); hi = Math.min(100, mx + pad); }
  else { lo = Math.min(0, mn); hi = mx + Math.max((mx - lo) * 0.08, 0.5); }
  if (hi - lo < 1e-6) hi = lo + 1;
  const step = niceStep((hi - lo) / 3);
  lo = Math.floor(lo / step + 1e-9) * step; hi = Math.ceil(hi / step - 1e-9) * step;
  if (key === 'batt') { lo = Math.max(0, lo); hi = Math.min(100, hi); }
  const ticks = []; for (let v = lo; v <= hi + step / 1e3; v += step) ticks.push(Math.round(v / step) * step);
  return { lo, hi, step, ticks };
}
// Min/max bucket decimation: about N buckets, each emits its lowest and highest sample in time order, so peaks survive.
// Returns { line, area } in a 1000 x 100 viewBox (x = time, y = value, padT/padB leave room for the lane title).
function buildPath(rows, key, dur, sc, N, wantArea) {
  const W = 1000, H = 100, PT = 22, PB = 6, span = Math.max(dur, 1e-6), bw = span / N;
  const X = (t) => (t / span * W).toFixed(1), Y = (v) => (PT + (1 - (Math.max(sc.lo, Math.min(sc.hi, v)) - sc.lo) / (sc.hi - sc.lo)) * (H - PT - PB)).toFixed(1);
  let line = '', area = '', open = false, lx = '0';
  const pt = (t, v) => {
    const x = X(t), y = Y(v);
    line += `${open ? 'L' : 'M'}${x} ${y}`;
    if (wantArea) area += open ? `L${x} ${y}` : `M${x} ${H}L${x} ${y}`;
    open = true; lx = x;
  };
  const brk = () => { if (open && wantArea) area += `L${lx} ${H}Z`; open = false; };
  const raw = rows.length <= N * 2.2;
  let bi = -1, mn = 0, mx = 0, tmn = 0, tmx = 0, prevT = -Infinity;
  const flush = () => {
    if (bi < 0) return;
    if (tmn === tmx) pt(tmn, mn); else if (tmn < tmx) { pt(tmn, mn); pt(tmx, mx); } else { pt(tmx, mx); pt(tmn, mn); }
    bi = -1;
  };
  for (let i = 0; i < rows.length; i++) {
    const r = rows[i], v = r[key]; if (typeof v !== 'number' || !Number.isFinite(v)) continue;
    const t = r.t;
    if (t - prevT > GAP_S) { flush(); brk(); }
    prevT = t;
    if (raw) { pt(t, v); continue; }
    const b = Math.min(N - 1, Math.max(0, Math.floor(t / bw)));
    if (b !== bi) { flush(); bi = b; mn = mx = v; tmn = tmx = t; }
    else { if (v < mn) { mn = v; tmn = t; } if (v > mx) { mx = v; tmx = t; } }
  }
  flush(); brk();
  return { line, area };
}
function lanePath(m, key, geoDur, sc, N, wantArea) {
  const ck = `${key}|${N}|${geoDur}|${sc.lo}|${sc.hi}|${wantArea ? 1 : 0}`;
  let p = m.paths.get(ck);
  if (!p) { if (m.paths.size > 24) m.paths.clear(); p = buildPath(m.rows, key, geoDur, sc, N, wantArea); m.paths.set(ck, p); }
  return p;
}
function timeTicks(dur, plotW) {
  const steps = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14400];
  const want = Math.max(2, plotW / 84); let step = steps[steps.length - 1];
  for (const s of steps) if (dur / s <= want) { step = s; break; }
  const out = []; for (let t = 0; t <= dur + 1e-6; t += step) out.push(t);
  return out;
}
const pctOf = (t, dur) => Math.max(0, Math.min(100, (t / Math.max(dur, 1e-6)) * 100));

// Runtime of the flight view that is on screen. P2b: use cacheFlightNodes() after re-rendering any part, and
// FL.hooks.push((t, sample, source) => ...) to be told on every cursor paint (map dot, readouts).
const FL = {
  d: null, m: null, cmp: null, geo: { dur: 1 }, root: null, hash: '', plotW: 760, laneH: 96, scrubW: 600, lane: 'alt',
  video: null, clipDur: NaN, videoBad: false, out: false, mode: '', raf: 0, vfc: 0, paintRaf: 0, seekPending: false, userSeekAt: 0,
  n: null, ro: null, scales: {}, hooks: [], drag: null, cmpEnd: 0,
  mapMode: 'route', drawn: '', map: null, media: [], story: null, dlOutside: null, hms: false,
};
// Times inside the flight view: a flight of 1 h or more uses h:mm:ss for every value ("0:30:00"), shorter ones mm:ss.
function fclock(s) {
  if (!FL.hms) return clock(s);
  const t = Math.round(Math.max(0, Number(s) || 0));
  return `${Math.floor(t / 3600)}:${String(Math.floor((t % 3600) / 60)).padStart(2, '0')}:${String(t % 60).padStart(2, '0')}`;
}
function flightPrepare(d, cmp) {
  const m = flightModel(d);
  FL.d = d; FL.m = m; FL.cmp = cmp; FL.scales = {};
  FL.geo = { dur: Math.max(m.dur, cmp ? flightModel(cmp).dur : 0, 1) };
  FL.hms = FL.geo.dur >= 3600;
  FL.cmpEnd = cmp ? flightModel(cmp).dur : 0;
}
function stripHtml(d, cmp) {
  const m = flightModel(d), mc = cmp ? flightModel(cmp) : null, dur = FL.geo.dur;
  const defs = laneDefs();
  if (!defs.some((def) => m.lanes[def.key].count > 0)) return `<div class="empty">${L('Sin datos de telemetría en este vuelo')}</div>`;
  const N = Math.max(120, Math.min(4000, Math.round(FL.plotW * 2)));
  const ticksT = timeTicks(dur, FL.plotW);
  const vgrid = ticksT.map((t) => { const x = (t / dur * 1000).toFixed(1); return `M${x} 0V100`; }).join('');
  const summary = [], lanes = [];
  for (const def of defs) {
    const ls = m.lanes[def.key], lc = mc && def.cmp ? mc.lanes[def.key] : null;
    if (!ls.count) {
      lanes.push(`<section class="lane is-empty" data-lane="${def.key}"><div class="lane-axis" aria-hidden="true"></div><div class="lane-title"><b>${def.name}</b><span class="lane-unit">${def.unit}</span></div><div class="lane-plot"><span class="lane-nodata">${L('Sin datos')}</span></div></section>`);
      continue;
    }
    const mn = Math.min(ls.min, lc && lc.count ? lc.min : Infinity), mx = Math.max(ls.max, lc && lc.count ? lc.max : -Infinity);
    const sc = laneScale(def.key, mn, mx); FL.scales[def.key] = sc;
    const dec = sc.step < 1 || sc.step % 1 ? 1 : 0;
    const ticks = sc.ticks.map((v) => `<span class="tick" data-top="${(22 + (1 - (v - sc.lo) / (sc.hi - sc.lo)) * 72).toFixed(1)}">${fmtNum(v, dec)}</span>`).join('');
    const hgrid = sc.ticks.map((v) => `M0 ${(22 + (1 - (v - sc.lo) / (sc.hi - sc.lo)) * 72).toFixed(1)}H1000`).join('');
    const p = lanePath(m, def.key, dur, sc, N, true);
    const pc = lc && lc.count ? lanePath(mc, def.key, dur, sc, N, false) : null;
    const statText = def.stat === 'max' ? L('máx. {v}', { v: def.fmt(ls.max) }) : L('mín. {v}', { v: def.fmt(ls.min) });
    summary.push(def.stat === 'max'
      ? L('{name}: máximo {v} a las {t}', { name: def.name, v: def.fmt(ls.max), t: fclock(ls.tMax) })
      : L('{name}: mínimo {v} a las {t}', { name: def.name, v: def.fmt(ls.min), t: fclock(ls.tMin) }));
    lanes.push(`<section class="lane" data-lane="${def.key}">
      <div class="lane-axis" aria-hidden="true">${ticks}</div>
      <div class="lane-plot">
        <svg viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true" focusable="false">
          <path class="g" d="${hgrid}${vgrid}" vector-effect="non-scaling-stroke"/>
          <path class="area" d="${p.area}"/>
          <path class="ln" d="${p.line}" vector-effect="non-scaling-stroke"/>
          ${pc ? `<path class="ln cmp" d="${pc.line}" vector-effect="non-scaling-stroke"/>` : ''}
        </svg>
        <div class="lane-title" aria-hidden="true"><b>${def.name}</b><span class="lane-unit">${def.unit}</span><span class="lane-stat">${statText}</span></div>
        ${pc ? '<i class="lane-dot cmp" aria-hidden="true"></i>' : ''}<i class="lane-dot" aria-hidden="true"></i>
        <div class="lane-flag" aria-hidden="true"><span class="fl-v"></span>${pc ? '<span class="fl-c"></span>' : ''}</div>
      </div>
    </section>`);
  }
  const pos = (t) => pctOf(t, dur).toFixed(3);
  const tags = m.incs.map((e, i) => {
    const w = Math.max(0.2, pctOf(e.b, dur) - pctOf(e.a, dur)), range = e.a === e.b ? fclock(e.a) : `${fclock(e.a)}–${fclock(e.b)}`;
    const need = Math.min(260, e.label.length * 6.6 + 44), wide = FL.plotW * w / 100 >= e.label.length * 6.6 + 36;
    const end = !wide && FL.plotW * (1 - pctOf(e.a, dur) / 100) < need && FL.plotW * pctOf(e.a, dur) / 100 > need / 2; // would run past the right edge: open leftwards
    return `<button type="button" class="band-tag${wide ? ' wide' : ''}${end ? ' end' : ''}" data-seek="${e.a}" data-l="${pos(e.a)}" data-w="${w.toFixed(3)}" title="${attr(`${e.label} · ${range}`)}" aria-label="${attr(L('{label}, {range}. Ir a este instante', { label: e.label, range }))}">${incidentIcon(e.code, 12)}<span>${esc(e.label)}</span></button>`;
  });
  const evName = (k) => (k === 'takeoff' ? L('Despegue') : L('Aterrizaje'));
  const evs = m.events.map((e) => `<button type="button" class="ev-tick" data-seek="${e.t}" data-l="${pos(e.t)}" title="${attr(`${evName(e.kind)} · ${fclock(e.t)}`)}" aria-label="${attr(L('{label}, {range}. Ir a este instante', { label: evName(e.kind), range: fclock(e.t) }))}"><svg viewBox="0 0 10 10" width="10" height="10" aria-hidden="true" focusable="false"><path d="M5 1 9 5 5 9 1 5z"/></svg></button>`);
  const bands = m.incs.map((e) => `<i class="band" data-l="${pos(e.a)}" data-w="${Math.max(0.15, pctOf(e.b, dur) - pctOf(e.a, dur)).toFixed(3)}"></i>`).join('');
  const evLines = m.events.map((e) => `<i class="evline" data-l="${pos(e.t)}"></i>`).join('');
  const edge = m.trunc ? m.last : m.dur, beyond = dur > edge + 0.5 ? `<i class="beyond" data-l="${pos(edge)}" data-w="${(100 - pctOf(edge, dur)).toFixed(3)}"></i>` : '';
  const axis = ticksT.map((t) => `<span data-l="${pos(t)}">${fclock(t)}</span>`).join('');
  const ct = fclock(state.cursor);
  return `<ul class="sr-only" id="strip-summary">${summary.map((s) => `<li>${esc(s)}</li>`).join('')}</ul>
    <div class="strip" id="strip" data-lane="${FL.lane}">
      <div class="band-row">${tags.join('')}${evs.join('')}</div>
      <div class="strip-body" id="strip-plots" role="slider" tabindex="0" aria-label="${attr(L('Gráficas de telemetría. Posición en el vuelo'))}" aria-controls="cursor-slider" aria-valuemin="0" aria-valuemax="${Math.round(m.dur)}" aria-valuenow="${Math.round(state.cursor)}" aria-valuetext="${attr(L('{a} de {b}', { a: ct, b: fclock(m.dur) }))}">
        ${lanes.join('')}
        <div class="bands-layer" aria-hidden="true">${beyond}${bands}${evLines}</div>
        <div class="cur-layer" aria-hidden="true"><i class="cur-line"></i></div>
        <div class="time-axis" aria-hidden="true">${axis}<span class="cur-time"></span></div>
      </div>
    </div>`;
}
// Static positions come from data-* attributes and are applied through the CSSOM (the CSP forbids style attributes).
function applyFlightPos(root) {
  $$('[data-l]', root).forEach((el) => {
    el.style.left = el.classList.contains('end') ? 'auto' : `${Number(el.dataset.l)}%`; el.style.setProperty('--l', `${Number(el.dataset.l)}%`);
    if (el.dataset.w !== undefined) el.style.setProperty('--w', `${Number(el.dataset.w)}%`);
  });
  $$('.tick[data-top]', root).forEach((el) => { el.style.top = `${Number(el.dataset.top)}%`; });
}
// Cached nodes for the paint loop (querying every frame is what made the old cursor expensive). Call again
// after re-rendering any part of the flight view that holds .js-* readouts or the map cursor.
function cacheFlightNodes() {
  const q = (s) => $$(s, $('#view') || document);
  const n = {
    time: q('.js-time'), tsec: q('.js-tsec'), alt: q('.js-cur-alt'), batt: q('.js-cur-batt'), age: q('.js-cur-age'), speed: q('.js-cur-speed'),
    calt: q('.js-cmp-alt'), cspeed: q('.js-cmp-speed'), cbatt: q('.js-cmp-batt'),
    status: q('.js-cur-status'), coord: q('.js-coord'), incKey: '', mapG: q('g[id$="-cursor"]'), slider: $('#cursor-slider'), head: $('#scrub-head'), fill: $('#scrub-fill'),
    ticks: $$('#strip-plots .time-axis > span[data-l]').map((el) => ({ el, f: Number(el.dataset.l) / 100, hw: Math.ceil((el.offsetWidth || el.textContent.length * 6.6) / 2), hide: false })),
    plots: $('#strip-plots'), line: $('#strip-plots .cur-line'), curTime: $('#strip-plots .cur-time'), lanes: {}, lastTs: '',
  };
  // Keep the first and last labels inside the plot even on narrow screens.
  for (const { el, hw } of n.ticks) {
    el.style.left = `clamp(${hw}px, var(--l), calc(100% - ${hw}px))`;
  }
  $$('#strip-plots .lane').forEach((el) => {
    const key = el.dataset.lane; if (!FL.scales[key]) return;
    n.lanes[key] = { dot: $('.lane-dot:not(.cmp)', el), dotc: $('.lane-dot.cmp', el), flag: $('.lane-flag', el), fv: $('.fl-v', el), fc: $('.fl-c', el), flip: false, last: '' };
  });
  FL.n = n;
}
function batteryClass(v) { return !Number.isFinite(v) ? '' : v < 25 ? 'low' : v < 50 ? 'mid' : 'high'; }
function missionIncidentCodes(m) {
  const cached = state.details.get(m.id);
  let codes = cached && Array.isArray(cached.incidents_data) ? cached.incidents_data.map(incidentCode) : [];
  if (!codes.length) codes = state.recent.filter((r) => r.mission_id === m.id).map(incidentCode);
  return Array.from(new Set(codes.filter(Boolean)));
}
// Count badge with the type icon(s) and an accessible label; data-inc-for lets lazy detail loads refine the icons.
function incBadge(m) {
  const n = Number(m.incidents) || 0;
  if (!n) return `<span class="inc zero" role="img" aria-label="${attr(L('Sin incidencias'))}">—</span>`;
  const codes = missionIncidentCodes(m);
  const names = codes.map((c) => incidentLabel({ code: c })).join(', ');
  const label = plural(n, '{n} incidencia', '{n} incidencias') + (names ? `: ${names}` : '');
  return `<span class="inc" role="img" aria-label="${attr(label)}" title="${attr(label)}">${(codes.slice(0, 2).map((c) => incidentIcon(c)).join('')) || incidentIcon('')}<b>${n}</b></span>`;
}
const incWrap = (m) => `<span class="inc-wrap" data-inc-for="${attr(m.id)}">${incBadge(m)}</span>`;
function battCell(v) {
  return Number.isFinite(v) ? `<span class="battery ${batteryClass(v)}"><span class="bv">${Math.round(v)} %</span><i><b data-w="${Math.max(0, Math.min(100, v))}"></b></i></span>` : '—';
}
function sortLabel(key) {
  return { newest: L('Más recientes'), '-newest': L('Más antiguas'), duration: L('Más largas'), '-duration': L('Más cortas'), distance: L('Más distancia'), '-distance': L('Menos distancia'),
    altitude: L('Más altitud'), '-altitude': L('Menos altitud'), battery: L('Menor batería'), '-battery': L('Mayor batería') }[key];
}
function historyTable(missions) {
  const th = (key, label, cls = '') => {
    const on = sortKey() === key;
    const caret = on ? `<svg class="caret ${sortDir() === 'ascending' ? 'up' : ''}" viewBox="0 0 8 8" width="8" height="8" aria-hidden="true" focusable="false"><path d="M1 2.5 4 6l3-3.5z" fill="currentColor"/></svg>` : '';
    return `<th scope="col" class="${cls}" aria-sort="${on ? sortDir() : 'none'}"><button type="button" id="sort-th-${key}" class="th-sort${on ? ' on' : ''}" data-sort="${key}">${label}${caret}</button></th>`;
  };
  const table = `<table class="table" aria-label="${attr(L('Misiones'))}"><thead><tr>${th('newest', L('Fecha'))}<th scope="col">${L('Misión')}</th><th scope="col" class="hide-m">${L('Fuente')}</th>${th('duration', L('Duración'), 'num')}${th('distance', L('Recorrido'), 'num')}${th('altitude', L('Altitud máx.'), 'num hide-m')}${th('battery', L('Batería'), 'num')}<th scope="col" class="num">${L('Incid.')}</th></tr></thead><tbody>` +
    missions.map((m) => {
      const d = fmtDateParts(m);
      return `<tr data-mission="${attr(m.id)}"><td class="date"><span>${esc(d.day)} ${esc(d.mon)}</span> <span class="d-rest">${esc(d.rest)}</span></td><td class="name"><a class="mname" href="#/vuelo/${encodeURIComponent(m.id)}">${esc(flightName(m.title))}</a></td><td class="hide-m">${esc(m.source)}</td><td class="num">${clock(m.duration_s)}</td><td class="num">${fmtDist(flown(m))}</td><td class="num hide-m">${fmtAlt(m.max_alt_m)}</td><td class="num">${battCell(m.min_battery)}</td><td class="num">${incWrap(m)}</td></tr>`;
    }).join('') + '</tbody></table>';
  const list = `<div class="mission-list">` + missions.map((m) => {
    const d = fmtDateParts(m);
    return `<a class="mission-row" href="#/vuelo/${encodeURIComponent(m.id)}" data-mission="${attr(m.id)}"><div class="mdate"><b>${esc(d.day)}</b><span>${esc(d.mon)}</span><span>${esc(d.rest)}</span></div><div class="mbody"><b>${esc(flightName(m.title))}</b><span>${[clock(m.duration_s), flown(m) >= 0 ? fmtDist(flown(m)) : L('sin GPS'), fmtBatt(m.min_battery)].join(' · ')}</span></div>${incWrap(m)}</a>`;
  }).join('') + '</div>';
  return `<div class="table-wrap">${table}</div>${list}`;
}
function daysSeg(id, current) {
  const b = (d, label) => `<button type="button" id="${id}-${d}" data-days="${d}" aria-pressed="${current === d}" class="${current === d ? 'on' : ''}">${label}</button>`;
  return `<div class="seg days-desktop" id="${id}" role="group" aria-label="${L('Rango')}">${b(7, '7 d')}${b(30, '30 d')}${b(0, L('Todo'))}</div>`;
}
// ---- History: KPI strip, route contact sheet, missions table, right rail ---------------------------------------
const TILE_MAX = 8;
function distParts(m) { return Number.isFinite(m) ? (m >= 1000 ? [fmtNum(m / 1000, 2), 'km'] : [String(Math.round(m)), 'm']) : ['—', '']; }
// Headline figures come from the server's filtered totals (they cover every flight, loaded or not); only the maximum
// altitude is not in them, so with a partial list it is a lower bound (shown as "≥").
function historyKpis() {
  const ms = state.missions, f = state.filtered || {};
  const sum = (key) => ms.reduce((a, m) => a + (Number(m[key]) || 0), 0);
  const tot = (fk, key) => Number.isFinite(f[fk]) ? f[fk] : sum(key);
  const alts = ms.map((m) => m.max_alt_m).filter(Number.isFinite);
  return {
    n: Number.isFinite(f.missions) ? f.missions : ms.length,
    dur: tot('duration_s', 'duration_s'),
    dist: tot('distance_m', 'distance_m'),
    inc: tot('incidents', 'incidents'),
    alt: alts.length ? Math.max(...alts) : NaN,
    partial: Number.isFinite(f.missions) && f.missions > ms.length,
  };
}
function kpiStrip() {
  const k = historyKpis(), [dv, du] = distParts(k.dist), au = Number.isFinite(k.alt) ? 'm' : '';
  const cell = (label, fig, unit, cls = '') => `<div class="kpi-cell ${cls}"><dt>${label}</dt><dd><b>${fig}</b>${unit ? `<i>${unit}</i>` : ''}</dd></div>`;
  return `<dl class="kpi-strip" aria-label="${attr(L('Resumen de los vuelos visibles'))}">${cell(L('Vuelos'), k.n)}${cell(L('En el aire'), clock(k.dur))}${cell(L('Distancia'), dv, du)}${cell(L('Altitud máx.'), (k.partial && au ? '≥ ' : '') + fmtNum(k.alt, 1), au)}${cell(L('Incidencias'), k.inc, '', k.inc ? 'has-inc' : '')}</dl>`;
}
function tileHtml(m, eyebrow) {
  const d = fmtDateParts(m), stamp = `${esc(d.day)} ${esc(d.mon)} ${esc(d.rest)}`, name = flightName(m.title);
  const map = `<span class="tile-map${Number(m.incidents) > 0 ? ' has-inc' : ''}" data-tile-map="${attr(m.id)}"><span class="tile-ph" aria-hidden="true"></span>${Number(m.incidents) > 0 ? `<span class="tile-inc">${incWrap(m)}</span>` : ''}</span>`;
  if (eyebrow) return `<a class="tile is-feature" href="#/vuelo/${encodeURIComponent(m.id)}" data-mission="${attr(m.id)}" title="${attr(name)}">${map}<span class="tile-meta"><span class="tile-eyebrow">${esc(eyebrow)}</span><span class="tile-name">${esc(name)}</span><span class="tile-facts">${stamp} · ${clock(m.duration_s)} · ${fmtDist(m.distance_m)}</span></span></a>`;
  return `<a class="tile" href="#/vuelo/${encodeURIComponent(m.id)}" data-mission="${attr(m.id)}" title="${attr(name)}">${map}<span class="tile-meta"><span class="sr-only">${esc(name)} · </span><b>${stamp}</b><span>${fmtDist(m.distance_m)} · ${clock(m.duration_s)}</span></span></a>`;
}
// How many route tiles fill the grid without holes: feature + 4 (4 columns), feature + 2 (3 columns), or a scroller on phones.
const MQ_PHONE = '(max-width: 760px)', MQ_MID = '(min-width: 901px) and (max-width: 1180px)';
function tileCount(n) {
  if (matchMedia(MQ_PHONE).matches) return Math.min(n, TILE_MAX);
  return [9, matchMedia(MQ_MID).matches ? 6 : 5, 3, 2, 1].find((s) => n >= s) || 0;
}
for (const q of [MQ_PHONE, MQ_MID]) matchMedia(q).addEventListener('change', () => { if ($('#view .tiles')) renderHistory(true); });
// Auto-fit route thumbnail: orange route, start mark (mint) and end mark (light).
function routeThumb(detail) {
  const p = projectRoutes([detail.route], 160, 100); if (!p) return '';
  const lines = (detail.route || []).map((line) => line.map(p.proj)).filter((l) => l.length > 1);
  const pts = (l) => l.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(' ');
  const s = p.proj(p.pts[0]), e = p.proj(p.pts[p.pts.length - 1]);
  return `<svg viewBox="0 0 160 100" preserveAspectRatio="xMidYMid meet" aria-hidden="true" focusable="false">${lines.map((l) => `<polyline points="${pts(l)}" fill="none" stroke="#ff5a2a" stroke-width="2.2" stroke-linejoin="round" stroke-linecap="round" pathLength="1" class="route-line"/>`).join('')}<circle cx="${s[0].toFixed(1)}" cy="${s[1].toFixed(1)}" r="3.6" fill="#8fe3b0" stroke="#000" stroke-width="1.6"/><circle cx="${e[0].toFixed(1)}" cy="${e[1].toFixed(1)}" r="3" fill="#f7f6f2" stroke="#000" stroke-width="1.6"/></svg>`;
}
function paintTile(m, detail, view) {
  const slot = $(`[data-tile-map="${CSS.escape(m.id)}"]`, view); if (!slot) return;
  const svg = detail && routeThumb(detail);
  const ph = $('.tile-ph', slot);
  if (ph) { if (svg) ph.outerHTML = svg; else ph.classList.add('none'); }
  if (detail) $$(`[data-inc-for="${CSS.escape(m.id)}"]`, view).forEach((w) => { w.innerHTML = incBadge(m); });
}
// Details are fetched lazily after first paint: concurrency 3, through the LRU, never for every mission.
async function loadTiles(ms, view, live) {
  const queue = ms.slice();
  const worker = async () => {
    while (queue.length && live()) {
      const m = queue.shift(); let d = null;
      try { d = await fetchDetail(m.id, { silent: true }); } catch (e) { d = null; }
      if (!live()) return;
      paintTile(m, d, view);
    }
  };
  await Promise.all([worker(), worker(), worker()]);
}
function contactSheet(tiles, gpsTotal, partial) {
  const newest = state.sort === 'newest', eyebrow = newest ? L('Último vuelo') : sortLabel(state.sort);
  const note = gpsTotal > tiles.length ? `<p class="sheet-note">${newest ? L('Mostrando los {n} más recientes', { n: tiles.length }) : L('Mostrando {n} · {sort}', { n: tiles.length, sort: sortLabel(state.sort) })}</p>` : '';
  const cls = tiles.length <= 3 ? `n${tiles.length}` : matchMedia(MQ_MID).matches ? 'cols3' : 'cols4';
  const meta = partial ? plural(gpsTotal, '{n} recorrido cargado', '{n} recorridos cargados') : plural(gpsTotal, '{n} recorrido', '{n} recorridos');
  return `<div class="card contact-card"><div class="card-head"><h2>${L('Recorridos')}</h2><span class="meta">${meta}</span></div>${tiles.length ? `<div class="tiles ${cls}">${tiles.map((m, i) => tileHtml(m, i ? '' : eyebrow)).join('')}</div>${note}` : `<div class="empty">${L('Todavía no hay recorridos con GPS.')}</div>`}</div>`;
}
function activityCard() {
  const act = dailyActivity(14), total = act.buckets.reduce((a, b) => a + b.count, 0);
  const bars = act.buckets.map((b) => `<i class="${b.count ? '' : 'is-empty'}" data-h="${act.max ? Math.max(6, Math.round(b.count / act.max * 100)) : 6}" title="${attr(dateShort(b.date) + ': ' + plural(b.count, '{n} vuelo', '{n} vuelos'))}"></i>`).join('');
  const list = act.buckets.filter((b) => b.count).map((b) => `<li>${esc(dateShort(b.date))}: ${plural(b.count, '{n} vuelo', '{n} vuelos')}</li>`).join('');
  return `<div class="card"><div class="card-head"><h2>${L('Actividad · 14 días')}</h2><span class="meta">${plural(total, '{n} vuelo', '{n} vuelos')}</span></div>
    <div class="activity-wrap"><div class="activity" aria-hidden="true">${bars}</div><div class="activity-axis" aria-hidden="true"><span>${esc(dateShort(act.buckets[0].date))}</span><span>${esc(dateShort(act.buckets[act.buckets.length - 1].date))}</span></div><ul class="sr-only">${list || `<li>${L('Sin vuelos en los últimos 14 días')}</li>`}</ul></div></div>`;
}
function incidentsCard() {
  const rows = state.recent.map((r) => `<a class="incident-row" href="#/vuelo/${encodeURIComponent(r.mission_id)}" data-mid="${attr(r.mission_id)}" data-start="${esc(Number(r.start_s) || 0)}"><span class="inc-type">${incidentIcon(incidentCode(r), 14)}</span><span class="inc-body"><b>${esc(incidentLabel(r))}</b><span class="low">${esc(flightRef(r.mission))}</span></span><span class="when">${clock(r.start_s)}</span></a>`).join('');
  return `<div class="card"><div class="card-head"><h2>${L('Incidencias recientes')}</h2><span class="meta">${L('Todo el historial')}</span></div>${rows || `<div class="low">${L('Sin incidencias registradas.')}</div>`}</div>`;
}
function batteryCard() {
  // Newest-first slice of the UNSORTED filtered list, drawn oldest to newest (QA-11).
  const batt = state.missions.filter((m) => Number.isFinite(m.min_battery)).slice(0, 8).reverse();
  if (!batt.length) return '';
  const min = Math.min(...batt.map((m) => m.min_battery)), avg = batt.reduce((a, m) => a + m.min_battery, 0) / batt.length;
  const alt = batt.map((m) => `${flightRef(m.title)}: ${Math.round(m.min_battery)} %`).join('; ');
  return `<div class="card"><div class="card-head"><h2>${L('Batería mínima')}</h2><span class="meta">${plural(batt.length, '{n} misión', '{n} misiones')}</span></div>
    <div class="kpi"><b>${Math.round(min)} %</b><span>${L('media {pct} %', { pct: Math.round(avg) })}</span></div>
    <div class="activity" role="img" aria-label="${attr(alt)}">${batt.map((m) => `<i class="batt-${batteryClass(m.min_battery)}" data-h="${Math.max(4, Math.min(100, m.min_battery))}" title="${attr(flightRef(m.title) + ': ' + Math.round(m.min_battery) + ' %')}"></i>`).join('')}</div></div>`;
}
function goMission(id, start) {
  if (start !== undefined && Number.isFinite(start)) state.pendingCursor = start;
  location.hash = '#/vuelo/' + encodeURIComponent(id);
}
function filterEmptyHtml() {
  const rangeOnly = !state.filter.q.trim() && !state.filter.source && state.filter.days;
  return `<div class="card empty-card"><div class="empty-ico" aria-hidden="true">${incidentIcon('no_telemetry', 22)}</div><h2>${rangeOnly ? L('No hay vuelos en este periodo') : L('Ningún vuelo coincide con estos filtros')}</h2><p class="sub">${rangeOnly ? L('Hay vuelos más antiguos en tu historial.') : L('Busca por fecha («18 dic»), archivo o fuente, o cambia el rango.')}</p><button class="btn" type="button" id="clear-history-filters">${rangeOnly ? L('Ver todo el historial') : L('Limpiar filtros')}</button></div>`;
}
// Mobile "Filtros" button, same icon, size and active-count badge in History and Gallery.
function filtersButton(n) {
  return `<button class="btn filters-mobile" id="open-filters" type="button" aria-label="${attr(n ? `${L('Filtros')} · ${plural(n, '{n} activo', '{n} activos')}` : L('Filtros'))}"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true" focusable="false"><path d="M4 6h16M7 12h10M10 18h4"/></svg>${L('Filtros')}${n ? `<span class="count-badge" aria-hidden="true">${n}</span>` : ''}</button>`;
}
async function renderHistory(quiet = false) {
  const gen = ++state.renderGen;
  navActive('history'); setCrumb([L('Historial'), L('Misiones')]); setTop();
  stopPlay();
  const view = $('#view');
  view.classList.toggle('quiet', quiet);
  const missions = sortedMissions();
  const nFilters = activeFilters('history').length;
  const shown = state.missions.length;
  const sortSelect = `<select id="sort-select" class="sort-select" aria-label="${attr(L('Ordenar misiones'))}">${Object.keys(SORT_DIR).flatMap((k) => [k, `-${k}`]).map((k) => `<option value="${k}"${state.sort === k ? ' selected' : ''}>${sortLabel(k)}</option>`).join('')}</select>`;
  const filterBtn = filtersButton(nFilters);
  const review = shown ? `<a href="#/resumen" id="open-review" class="btn">${CometaReview.icon('chart')}${L('Analizar vuelo')}</a>` : '';
  const head = `<div class="row-head"><div><h1>${L('Historial de vuelo')}</h1><p class="sub">${plural(state.stored, '{shown} de {n} vuelo', '{shown} de {n} vuelos', { shown })}</p></div>
    <div class="row-actions">${daysSeg('days-seg', state.filter.days)}${sortSelect}${filterBtn}${review}</div></div>${filterChips('history')}`;
  if (!shown) {
    view.innerHTML = `${head}${filterEmptyHtml()}`;
  } else {
    const gps = missions.filter((m) => m.has_gps);
    const tiles = gps.slice(0, tileCount(gps.length));
    const hidden = Math.max(0, (Number(state.filtered.missions) || 0) - shown);
    const right = `<div class="stack rail"><div id="live-card" class="hidden"></div>${activityCard()}${incidentsCard()}${batteryCard()}</div>`;
    view.innerHTML = `${head}${kpiStrip()}
      <div class="layout"><div class="stack main-col">${contactSheet(tiles, gps.length, hidden > 0)}
        <div class="card missions-card"><div class="card-head"><h2>${L('Misiones')}</h2><span class="meta">${sortLabel(state.sort)}</span></div>${historyTable(missions)}${loadMoreHtml(hidden)}</div>
      </div>${right}</div>`;
  }
  applyBars(view);
  bindFilterChips(view, 'history');
  const clearBtn = $('#clear-history-filters');
  if (clearBtn) clearBtn.onclick = () => { resetFilters('history', 0); refreshHistory(); };
  const sortEl = $('#sort-select'); if (sortEl) sortEl.onchange = () => { state.sort = sortEl.value; keepFocus(() => renderHistory(true)); };
  $$('.th-sort', view).forEach((b) => b.onclick = () => { state.sort = state.sort === b.dataset.sort ? `-${state.sort}` : b.dataset.sort; keepFocus(() => renderHistory(true)); });
  $$('#days-seg button').forEach((b) => b.onclick = () => { state.filter.days = Number(b.dataset.days) || 0; refreshHistory(); });
  const fb = $('#open-filters'); if (fb) fb.onclick = () => openFilterSheet('history');
  // Row click is an enhancement over the real links; tiles and rows highlight each other.
  $$('tr[data-mission]', view).forEach((row) => row.addEventListener('click', (ev) => { if (!ev.target.closest('a, button')) goMission(row.dataset.mission); }));
  $$('.incident-row', view).forEach((a) => a.addEventListener('click', (ev) => { ev.preventDefault(); goMission(a.dataset.mid, Number(a.dataset.start)); }));
  const more = $('#load-more'); if (more) more.onclick = () => loadMore(more);
  startLive();
  if (shown) loadTiles(missions.filter((m) => m.has_gps).slice(0, tileCount(missions.filter((m) => m.has_gps).length)), view, () => gen === state.renderGen);
}
// "Cargar más": appends the next page, then repaints in place (no entrance replay) keeping scroll and focus.
function loadMoreHtml(hidden) {
  if (hidden <= 0) return '';
  const hint = state.sort !== 'newest' ? ` <span class="low">${L('El orden solo afecta a los vuelos cargados.')}</span>` : '';
  return `<div class="load-more"><p id="load-more-status" tabindex="-1">${plural(Number(state.filtered.missions) || 0, '{shown} de {n} vuelo cargado', '{shown} de {n} vuelos cargados', { shown: state.missions.length })}${hint}</p><button class="btn" id="load-more" type="button">${L('Cargar más')}</button></div>`;
}
async function loadMore(btn) {
  const before = state.missions.length, y = window.scrollY, label = btn.textContent;
  btn.disabled = true; btn.setAttribute('aria-busy', 'true'); btn.textContent = L('Cargando…');
  try {
    if (!(await loadList({ append: true })) || !onHistoryRoute() || !btn.isConnected) return; // a newer filter took over and repaints the list itself
    await renderHistory(true);
    window.scrollTo(0, y);
    const again = $('#load-more');
    const next = again || $$('.table tbody tr a.mname, .mission-list .mission-row').filter((a) => a.offsetParent !== null)[before];
    if (next) next.focus({ preventScroll: true });
  } catch (e) {
    if (e.message !== 'unauthorized') toast(L('No se pudieron cargar más vuelos'), 'warn');
    btn.disabled = false; btn.removeAttribute('aria-busy'); btn.textContent = label;
  }
}
// ---- First run: onboarding plate (cloud with devices, cloud without, local) -----------------------------------
function downloadUrl() { return LOCALE.startsWith('es') ? 'https://cometapp.org/es/#download' : 'https://cometapp.org/#download'; }
function devicesHtml(devices) {
  if (!devices.length) return '';
  const rows = devices.map((d) => `<li><span class="dev-name">${icon('host', 14)}${esc(d.name || L('Equipo'))}</span><span class="low">${L('visto {when}', { when: fmtRel(Number(d.last_seen)) })}</span></li>`).join('');
  return `<div class="ob-linked"><span class="pulse" aria-hidden="true"></span><b>${L('Equipo vinculado. Esperando tu primer vuelo')}</b></div><div class="ob-devs-label">${L('Equipos vinculados')}</div><ul class="ob-devs">${rows}</ul>`;
}
async function renderFirstRun() {
  const gen = ++state.renderGen;
  navActive('history'); setCrumb([L('Historial'), L('Misiones')]); setTop();
  stopPlay(); stopLive();
  const cloud = state.cloud, view = $('#view');
  const step = (n, title, body, link) => `<li class="ob-step" data-step="${n}"><span class="ob-num" aria-hidden="true">0${n}</span><div><b>${title}</b><p>${body}</p>${link || ''}</div></li>`;
  const steps = cloud
    ? step(1, L('Instala Cometa de escritorio'), L('Para macOS (Apple Silicon) y Windows.'), `<a class="ob-link" href="${attr(downloadUrl())}" target="_blank" rel="noopener">${L('Descargar Cometa')} →</a>`) +
      step(2, L('Vincula el equipo'), L('Ajustes › Panel web y nube. Escribe el código de 8 caracteres en la página de vinculación.'), `<a class="ob-link" href="/device">${L('Abrir la vinculación')} →</a>`) +
      step(3, L('Termina un vuelo'), L('Se sube solo y aparece aquí.'))
    : step(1, L('Abre Cometa en este ordenador'), L('El panel lee los vuelos que Cometa guarda en él.')) +
      step(2, L('Graba un vuelo o prueba el simulador'), L('Pulsa F9 en Cometa para empezar sin dron conectado.')) +
      step(3, L('Vuelve aquí'), L('Los vuelos guardados aparecen en este historial.'));
  const ghost = `<div class="ob-ghost" aria-hidden="true"><span class="ob-ghost-label">${L('Así se verá')}</span><div class="gh-row"><i></i><i></i><i></i><i></i></div><div class="gh-row"><i></i><i></i><i></i><i></i></div><svg viewBox="0 0 220 90" preserveAspectRatio="xMidYMid meet" focusable="false"><path d="M8 70C40 66 52 30 86 36S128 74 160 52 196 14 212 18" fill="none" stroke="#ff5a2a" stroke-width="2" stroke-dasharray="5 5" stroke-linecap="round"/><circle cx="8" cy="70" r="3.5" fill="#8fe3b0"/><circle cx="212" cy="18" r="3" fill="#f7f6f2"/></svg></div>`;
  view.innerHTML = `<div class="row-head"><div><h1>${L('Historial de vuelo')}</h1><p class="sub">${cloud ? L('Aún no hay vuelos en tu cuenta.') : L('Aún no hay vuelos guardados en este equipo.')}</p></div></div>
    <section class="onboard" aria-labelledby="ob-title"><div class="ob-main"><p class="ob-kicker">${L('Primeros pasos')}</p><h2 id="ob-title">${cloud ? L('Tu nube está lista') : L('Todo listo para tu primer vuelo')}</h2><p class="ob-lead">${cloud ? L('Gestiona copias de tus vuelos sin controlar el dron ni cambiar sus ajustes.') : L('Este panel solo lee tu carpeta de vuelos: no vuela, no graba y no cambia ajustes.')}</p><ol class="ob-steps">${steps}</ol><div class="ob-devices" id="ob-devices" aria-live="polite"></div></div>${ghost}</section>`;
  if (!cloud) return;
  const devices = await refreshDevices();
  if (gen !== state.renderGen || !devices || !devices.length) return;
  const zone = $('#ob-devices'); if (zone) zone.innerHTML = devicesHtml(devices);
  $$('.ob-step[data-step="1"], .ob-step[data-step="2"]', view).forEach((el) => { el.classList.add('is-done'); const b = $('b', el); if (b) b.insertAdjacentHTML('afterend', `<span class="ob-done">${icon('check', 12)}${L('Hecho')}</span>`); });
}

// ---- Shared cursor (P2a) -------------------------------------------------------------------------------------
// One cursor in seconds drives charts, scrubber, map dot, readouts and video. setCursor(t, source) is the only entry point.
//   source: 'user' | 'slider' | 'chart' | 'key' | 'story' | 'map' (P2b) seek the video; 'video' and 'clock' come from playback and never seek.
// Moving the cursor only marks the paint dirty: paintCursor() runs once per frame and only touches transforms and text.
const LANE_FMT = { alt: fmtAlt, speed: fmtSpeed, batt: fmtBatt, age: fmtAge };
function setTxt(els, text) { for (const el of els) if (el._v !== text) { el.textContent = text; el._v = text; } }
function setCursor(t, source = 'user') {
  const d = state.detail; if (!d) return;
  if (source === true) source = 'video'; else if (source === false) source = 'user';
  const dur = FL.d === d ? FL.m.dur : Math.max(0, Number(d.duration_s) || 0);
  state.cursor = Number.isFinite(t) ? Math.max(0, Math.min(dur, t)) : 0;
  state.cursorSource = source;
  if (source !== 'video' && source !== 'clock') FL.seekPending = true;
  if (!FL.paintRaf) FL.paintRaf = requestAnimationFrame(paintCursor);
}
function paintCursor() {
  if (FL.paintRaf) { cancelAnimationFrame(FL.paintRaf); FL.paintRaf = 0; }
  const d = state.detail, n = FL.n;
  if (!d || !n || FL.d !== d || !FL.root || !FL.root.isConnected) return;
  if (FL.seekPending) { FL.seekPending = false; syncVideo(state.cursor); }
  const t = state.cursor, m = FL.m, s = sampleAt(d, t) || {};
  const ts = fclock(t);
  if (ts !== n.lastTs) {
    n.lastTs = ts; setTxt(n.time, ts);
    const vt = L('{a} de {b}', { a: ts, b: fclock(m.dur) });
    if (n.slider) n.slider.setAttribute('aria-valuetext', vt);
    if (n.plots) { n.plots.setAttribute('aria-valuenow', String(Math.round(t))); n.plots.setAttribute('aria-valuetext', vt); }
  }
  setTxt(n.tsec, fmtNum(t, 1));
  if (n.slider) n.slider.value = String(t);
  const fx = m.dur > 0 ? t / m.dur : 0;
  if (n.head) n.head.style.transform = `translate3d(${(fx * FL.scrubW).toFixed(1)}px,0,0)`;
  if (n.fill) n.fill.style.transform = `scaleX(${fx.toFixed(5)})`;
  setTxt(n.alt, s.alt !== undefined ? fmtAlt(s.alt) : '—');
  setTxt(n.batt, s.batt !== undefined ? fmtBatt(s.batt) : '—');
  setTxt(n.age, s.age !== undefined ? fmtAge(s.age) : '—');
  setTxt(n.speed, s.speed !== undefined ? fmtSpeed(s.speed) : '—');
  if (FL.cmp) { // the compared flight at the same second; "—" once it is over
    const c = t <= FL.cmpEnd ? sampleAt(FL.cmp, t) || {} : {};
    setTxt(n.calt, c.alt !== undefined ? fmtAlt(c.alt) : '—'); setTxt(n.cspeed, c.speed !== undefined ? fmtSpeed(c.speed) : '—'); setTxt(n.cbatt, c.batt !== undefined ? fmtBatt(c.batt) : '—');
  }
  // Red status line only while the cursor is inside an incident (icon + text, never colour alone).
  const inc = m.incs.find((e) => t >= e.a && t <= e.b), ik = inc ? `${inc.code}|${inc.label}` : '';
  if (ik !== n.incKey) {
    n.incKey = ik;
    for (const el of n.status) {
      el.classList.toggle('hidden', !inc);
      if (inc) { el.children[0].innerHTML = incidentIcon(inc.code, 14); el.children[1].textContent = L('En incidencia: {label}', { label: inc.label }); }
    }
  }
  setTxt(n.coord, s.lat !== undefined && s.lon !== undefined ? `${Number(s.lat).toFixed(5)}, ${Number(s.lon).toFixed(5)}` : '—');
  if (n.mapG.length) {
    const mv = FL.map;
    for (const g of n.mapG) {
      if (!mv || s.lat === undefined || s.lon === undefined) { g.style.display = 'none'; continue; }
      g.style.display = ''; const [x, y] = mv.v.proj(s.lat, s.lon); g.setAttribute('transform', `translate(${x.toFixed(1)} ${y.toFixed(1)})`);
    }
  }
  if (n.line) {
    const x = Math.max(0, Math.min(1, t / FL.geo.dur)) * FL.plotW, sc2 = FL.cmp ? sampleAt(FL.cmp, t) : null;
    n.line.style.transform = `translate3d(${x.toFixed(1)}px,0,0)`;
    if (n.curTime) {
      const px = Math.max(28, Math.min(FL.plotW - 28, x));
      n.curTime.textContent = ts; n.curTime.style.transform = `translate3d(${px.toFixed(1)}px,0,0)`;
      for (const k of n.ticks) {
        const center = Math.max(k.hw, Math.min(FL.plotW - k.hw, k.f * FL.plotW));
        const hide = Math.abs(center - px) < 31 + k.hw;
        if (hide !== k.hide) { k.hide = hide; k.el.classList.toggle('is-hid', hide); }
      }
    }
    for (const key in n.lanes) {
      const ln = n.lanes[key], sc = FL.scales[key], v = s[key], fmt = LANE_FMT[key];
      if (typeof v === 'number' && sc) {
        const txt = fmt(v), yu = 22 + (1 - (Math.max(sc.lo, Math.min(sc.hi, v)) - sc.lo) / (sc.hi - sc.lo)) * 72;
        ln.dot.hidden = false; ln.dot.style.transform = `translate3d(${x.toFixed(1)}px,${(yu / 100 * FL.laneH).toFixed(1)}px,0)`;
        if (ln.fv._v !== txt) { ln.fv.textContent = txt; ln.fv._v = txt; }
      } else { ln.dot.hidden = true; if (ln.fv._v !== '—') { ln.fv.textContent = '—'; ln.fv._v = '—'; } }
      if (ln.dotc) {
        const cv = sc2 && t <= FL.cmpEnd ? sc2[key] : undefined;
        if (typeof cv === 'number') {
          const yc = 22 + (1 - (Math.max(sc.lo, Math.min(sc.hi, cv)) - sc.lo) / (sc.hi - sc.lo)) * 72, ctx = fmt(cv);
          ln.dotc.hidden = false; ln.dotc.style.transform = `translate3d(${x.toFixed(1)}px,${(yc / 100 * FL.laneH).toFixed(1)}px,0)`;
          if (ln.fc._v !== ctx) { ln.fc.textContent = ctx; ln.fc._v = ctx; }
          ln.fc.hidden = false;
        } else { ln.dotc.hidden = true; if (ln.fc._v !== '—') { ln.fc.textContent = '—'; ln.fc._v = '—'; } ln.fc.hidden = false; }
      }
      ln.flag.style.transform = `translate3d(${x.toFixed(1)}px,0,0)`;
      const flip = x > FL.plotW - 120; if (flip !== ln.flip) { ln.flip = flip; ln.flag.classList.toggle('flip', flip); }
    }
  }
  for (const h of FL.hooks) h(t, s, state.cursorSource);
}
function flightResized() {
  const had = FL.plotW;
  measureFlight();
  if (Math.abs(FL.plotW - had) >= 24 && $('#strip-wrap')) rebuildStrip(); else paintCursor();
  buildMap(false); balanceFlight();
}
// Desktop: both columns end together. The chart lanes stretch or tighten a little (80-134 px) to the height of the side column;
// a story longer than that scrolls inside its card instead of leaving an empty area under the charts.
function balanceFlight() {
  const tele = $('.tele'), side = $('.fl-side'), sw = $('#story-wrap'), lanes = $$('#strip-plots .lane:not(.is-empty)'); if (!tele || !side || !sw) return;
  tele.style.removeProperty('--lane-h'); sw.style.maxHeight = ''; sw.classList.remove('is-scroll');
  if (!window.matchMedia('(min-width: 901px)').matches || !lanes.length || !$('#strip-plots')) { measureFlight(); return; }
  const rest = tele.offsetHeight - lanes.length * lanes[0].offsetHeight, lane = Math.max(80, Math.min(134, Math.round((side.offsetHeight - rest) / lanes.length)));
  tele.style.setProperty('--lane-h', `${lane}px`);
  const over = side.offsetHeight - tele.offsetHeight;
  if (over > 56) { // a small difference is not worth hiding a step; a bigger one scrolls inside the card, with a fade as hint
    sw.style.maxHeight = `${Math.max(220, sw.offsetHeight - over)}px`; sw.classList.add('is-scroll');
    sw.onscroll = () => sw.classList.toggle('at-end', sw.scrollTop + sw.clientHeight >= sw.scrollHeight - 2); sw.onscroll();
  }
  measureFlight(); paintCursor();
}
function measureFlight() {
  const layer = $('#strip-plots .cur-layer');
  if (layer) { const w = layer.getBoundingClientRect().width; if (w > 40) FL.plotW = w; }
  for (const lp of $$('#strip-plots .lane:not(.is-empty) .lane-plot')) if (lp.offsetHeight > 20) { FL.laneH = lp.offsetHeight; break; }
  const sc = $('#scrub'); if (sc && sc.clientWidth > 40) FL.scrubW = sc.clientWidth;
}
function rebuildStrip() {
  const wrap = $('#strip-wrap'); if (!wrap || !FL.d) return;
  const focused = document.activeElement && document.activeElement.id === 'strip-plots';
  wrap.innerHTML = stripHtml(FL.d, FL.cmp); applyFlightPos(wrap);
  measureFlight(); cacheFlightNodes();
  if (focused) focusById('strip-plots');
  cmpUi(); balanceFlight(); paintCursor();
}
// Everything that only exists while another flight is compared: clear button, legend, readout block.
function cmpUi() {
  const c = FL.cmp, clr = $('#cmp-clear'), chip = $('#cmp-chip'), leg = $('#cmp-legend'), rc = $('#ro-cmp');
  if (clr) clr.classList.toggle('hidden', !c);
  if (leg) leg.classList.toggle('hidden', !c);
  if (chip) chip.querySelector('span').textContent = c ? L('vs {title} · {date}', { title: flightName(c.title), date: fmtStamp(c.start) }) : '';
  if (rc) { rc.classList.toggle('hidden', !c); $('#ro-cmp-name').textContent = c ? flightRef(c.title) : ''; }
}

// ---- Video sync (P2a) ----------------------------------------------------------------------------------------
// Flight time and video time are the same clock: video.currentTime = cursor seconds (offset 0, as the previous code assumed).
// The clip may be shorter than the flight: past its end the video pauses and the panel says so.
function setClipOut(out) {
  if (out === FL.out) return; FL.out = out;
  $$('#clip-out, #clip-chip').forEach((el) => el.classList.toggle('hidden', !out));
}
function clipUi() {
  const dur = FL.m ? FL.m.dur : 0, bar = $('#scrub-clip');
  if (bar) {
    const on = FL.video && !FL.videoBad && Number.isFinite(FL.clipDur) && dur > 0;
    bar.classList.toggle('hidden', !on);
    if (on) bar.style.width = `${Math.min(100, FL.clipDur / dur * 100)}%`;
  }
  setClipOut(!!(FL.video && !FL.videoBad && Number.isFinite(FL.clipDur) && state.cursor > FL.clipDur + 0.05));
}
function syncVideo(t) {
  const v = FL.video; if (!v || FL.videoBad) return;
  const out = Number.isFinite(FL.clipDur) && t > FL.clipDur + 0.05;
  setClipOut(out);
  if (out) { if (!v.paused) v.pause(); return; }
  FL.userSeekAt = performance.now();
  if (Math.abs(v.currentTime - t) > 0.04) { try { v.currentTime = t; } catch (e) { /* metadata not ready: loadedmetadata re-syncs */ } }
}
function flushSeek() { if (FL.seekPending) { FL.seekPending = false; syncVideo(state.cursor); } }
function stopFollow() {
  if (FL.vfc && FL.video && FL.video.cancelVideoFrameCallback) { try { FL.video.cancelVideoFrameCallback(FL.vfc); } catch (e) { /* ignore */ } }
  FL.vfc = 0; if (FL.raf) cancelAnimationFrame(FL.raf); FL.raf = 0;
}
// While the video plays it drives the cursor (per presented frame when the browser can tell us, else per animation frame).
function followVideo() {
  stopFollow(); const v = FL.video; if (!v) return;
  const step = (now, meta) => {
    FL.vfc = 0; FL.raf = 0;
    if (FL.video !== v || v.paused || v.ended) return;
    if (!v.seeking && !FL.drag && performance.now() - FL.userSeekAt > 160) { setCursor(meta && Number.isFinite(meta.mediaTime) ? meta.mediaTime : v.currentTime, 'video'); paintCursor(); }
    if (v.currentTime >= FL.m.dur) { v.pause(); return; } // the clip runs on past the end of the flight: stop there
    if (v.requestVideoFrameCallback) FL.vfc = v.requestVideoFrameCallback(step); else FL.raf = requestAnimationFrame(step);
  };
  if (v.requestVideoFrameCallback) FL.vfc = v.requestVideoFrameCallback(step); else FL.raf = requestAnimationFrame(step);
}
function releaseFlight() {
  stopPlay();
  // Detached controls must not dispatch scrubs while the next view is loading.
  if (state.session && FL.root?.isConnected) {
    const loading = document.createElement('p');
    loading.className = 'muted';
    loading.setAttribute('role', 'status');
    loading.textContent = L('Cargando…');
    $('#view').replaceChildren(loading);
  }
  const previous = FL.video;
  FL.video = null;
  if (previous) { previous.removeAttribute('src'); previous.load(); }
  if (FL.ro) FL.ro.disconnect();
  if (FL.dlOutside) document.removeEventListener('pointerdown', FL.dlOutside);
  if (FL.roRaf) cancelAnimationFrame(FL.roRaf);
  if (FL.paintRaf) cancelAnimationFrame(FL.paintRaf);
  FL.dlOutside = FL.ro = FL.root = FL.n = FL.drag = null;
  FL.d = FL.m = FL.cmp = FL.map = FL.story = null;
  FL.roRaf = FL.paintRaf = 0;
  FL.media = []; FL.hooks.length = 0;
  FL.seekPending = false;
}

function bindFlightVideo(v) {
  FL.video = v; FL.videoBad = false; FL.clipDur = NaN; FL.out = false;
  if (!v) return;
  v.addEventListener('loadedmetadata', () => { if (FL.video !== v) return; FL.clipDur = Number(v.duration); v.playbackRate = state.rate; clipUi(); if (state.cursor > 0) syncVideo(state.cursor); });
  v.addEventListener('play', () => { if (FL.video !== v) return; FL.mode = 'video'; state.playing = true; syncPlayUi(); followVideo(); });
  v.addEventListener('pause', () => {
    if (FL.video !== v) return;
    stopFollow(); if (FL.mode === 'video') { FL.mode = ''; state.playing = false; syncPlayUi(); }
    if (!FL.out && !v.seeking && !FL.drag && FL.video === v) { setCursor(v.currentTime, 'video'); paintCursor(); }
  });
  v.addEventListener('ended', () => { if (FL.video !== v) return; stopFollow(); FL.mode = ''; state.playing = false; syncPlayUi(); if (Number.isFinite(v.duration)) { setCursor(v.duration, 'video'); paintCursor(); clipUi(); } });
  // A seek the user makes with the native video controls moves the whole cursor; our own seeks are ignored for a moment.
  v.addEventListener('seeking', () => { if (performance.now() - FL.userSeekAt > 300 && FL.video === v) { setCursor(v.currentTime, 'video'); paintCursor(); } });
  v.addEventListener('error', () => { if (FL.video !== v) return; FL.videoBad = true; FL.clipDur = NaN; setClipOut(false); clipUi(); renderRates(); toast(videoFailText(v)); });
}

// MediaError 4 covers both an undecodable file (old MPEG-4 Part 2 recordings) and a failed request: blame neither.
function videoFailText(v) {
  return v.error && v.error.code === 4
    ? L('No se pudo cargar el vídeo. Si es una grabación antigua, descarga el archivo para verlo en otro reproductor.')
    : L('No se pudo cargar el vídeo.');
}

// ---- Transport (P2a) -----------------------------------------------------------------------------------------
function rateOptions() { return FL.video && !FL.videoBad ? [1, 2] : [1, 4, 16]; }
function renderRates() {
  const box = $('#tp-rates'); if (!box) return;
  const opts = rateOptions(); if (!opts.includes(state.rate)) setRate(1);
  box.innerHTML = opts.map((r) => `<button type="button" data-rate="${r}" aria-pressed="${state.rate === r}" class="${state.rate === r ? 'on' : ''}">${r}×</button>`).join('');
}
function setRate(r) {
  state.rate = r; if (FL.video && !FL.videoBad) { try { FL.video.playbackRate = r; } catch (e) { /* ignore */ } }
  $$('#tp-rates button').forEach((b) => { const on = Number(b.dataset.rate) === r; b.classList.toggle('on', on); b.setAttribute('aria-pressed', String(on)); });
}
function syncPlayUi() {
  const b = $('#play-btn'); if (b) b.setAttribute('aria-pressed', state.playing ? 'true' : 'false');
  const mw = $('#map-wrap'); if (mw) mw.classList.toggle('is-playing', !!state.playing);
}
function stopPlay() {
  stopFollow();
  const v = FL.video; if (v && !v.paused) { try { v.pause(); } catch (e) { /* ignore */ } }
  FL.mode = ''; state.playing = false; syncPlayUi();
}
// Real-time playback without video: the cursor advances by wall-clock time x speed, never by a fixed loop.
function startClock() {
  stopFollow(); FL.mode = 'clock'; state.playing = true; syncPlayUi();
  let last = performance.now();
  const tick = (now) => {
    if (!state.playing || FL.mode !== 'clock') return;
    const dt = Math.min(0.25, Math.max(0, (now - last) / 1000)); last = now;
    const t = state.cursor + dt * state.rate;
    if (t >= FL.m.dur) { setCursor(FL.m.dur, 'clock'); paintCursor(); stopPlay(); return; }
    if (!FL.drag) { setCursor(t, 'clock'); paintCursor(); }
    FL.raf = requestAnimationFrame(tick);
  };
  FL.raf = requestAnimationFrame(tick);
}
function playFlight() {
  const v = FL.video; flushSeek();
  if (state.cursor >= FL.m.dur - 0.05) { setCursor(0, 'user'); flushSeek(); }
  const usable = v && !FL.videoBad;
  const inClip = usable && !(Number.isFinite(FL.clipDur) && state.cursor >= FL.clipDur - 0.05);
  if (inClip) {
    v.playbackRate = state.rate;
    const p = v.play(); if (p && p.catch) p.catch(() => { if (FL.video === v && !state.playing) { toast(L('No se pudo reproducir el vídeo')); startClock(); } });
    return;
  }
  startClock();
}
function togglePlay() {
  if (!state.detail || FL.d !== state.detail) return;
  if (state.playing) stopPlay(); else playFlight();
}
// Keys shared by the transport slider, the chart slider and the page: Left/Right 1 s (Shift 10 s), Home/End, Space.
function seekKey(ev, own) {
  if (!state.detail || FL.d !== state.detail || ev.altKey || ev.ctrlKey || ev.metaKey) return false;
  const big = ev.shiftKey ? 10 : 1, k = ev.key; let t;
  if (k === 'ArrowLeft' || (own && k === 'ArrowDown')) t = state.cursor - big;
  else if (k === 'ArrowRight' || (own && k === 'ArrowUp')) t = state.cursor + big;
  else if (own && k === 'PageDown') t = state.cursor - 10;
  else if (own && k === 'PageUp') t = state.cursor + 10;
  else if (k === 'Home') t = 0;
  else if (k === 'End') t = FL.m.dur;
  else if (k === ' ' || k === 'Spacebar') { ev.preventDefault(); togglePlay(); return true; }
  else return false;
  ev.preventDefault(); setCursor(t, 'key'); return true;
}
const FLIGHT_OWN_KEYS = 'video, input, select, textarea, button, a[href], summary, [contenteditable], [role="slider"], [role="button"], [role="tab"]';
// ---- Flight header, downloads, readout, story (P2b) ----------------------------------------------------------
// Verdict first: how did it go (status chip, one line of real numbers, a jump to the first incident), then four figures.
function flightHeadHtml(d) {
  const m = flightModel(d), n = m.incs.length, be = m.battEnds, used = be ? Math.max(0, be.first - be.last) : NaN;
  const sum = [fclock(d.duration_s)];
  if (flown(d) >= 0) sum.push(fmtDist(flown(d)));
  if (be) sum.push(L('batería {a} → {b}', { a: fmtBatt(be.first), b: fmtBatt(be.last) }));
  const chip = n
    ? `<span class="v-chip bad">${icon('alert', 15)}<span>${plural(n, '{n} incidencia', '{n} incidencias')}</span></span>`
    : `<span class="v-chip ok">${icon('check', 15)}<span>${L('Sin incidencias')}</span></span>`;
  const go = n && m.n ? `<button type="button" class="btn sm v-go" id="v-go" data-t="${m.incs[0].a}">${flIcon('go', 13)}<span>${n > 1 ? L('Ver primera incidencia {t}', { t: fclock(m.incs[0].a) }) : L('Ver incidencia {t}', { t: fclock(m.incs[0].a) })}</span></button>` : '';
  const dist = distParts(flown(d)), alt = Number.isFinite(d.max_alt_m) ? Number(d.max_alt_m).toLocaleString(LOCALE, { maximumFractionDigits: 1 }) : '—', au = Number.isFinite(d.max_alt_m) ? 'm' : '';
  const kpi = (label, val, unit) => `<div class="kpi4-cell"><dt>${label}</dt><dd><b>${val}</b>${unit ? `<i>${unit}</i>` : ''}</dd></div>`;
  const peak = Number.isFinite(d.peak_age_ms)
    ? `${fmtAge(d.peak_age_ms)} · ${fclock(d.peak_age_s || 0)} <button type="button" class="link-btn" id="peak-go" data-t="${Number(d.peak_age_s) || 0}">${L('Ir al pico')}</button>` : '—';
  const more = (label, val) => `<div><dt>${label}</dt><dd>${val}</dd></div>`;
  return `<div class="fl-head"><div class="fl-title"><h1>${esc(flightName(d.title))}</h1><p class="sub">${esc(fmtDate(d))} · ${esc(d.source)} · ${esc(samplesLine(d))}</p></div>${downloadsHtml(d)}</div>
    <div class="verdict ${n ? 'bad' : 'ok'}" role="group" aria-label="${attr(L('Resumen del vuelo'))}">${chip}<span class="v-sum mono">${esc(sum.join(' · '))}</span>${go}</div>${m.n ? `
    <dl class="kpi4">${kpi(L('Duración'), fclock(d.duration_s), '')}${kpi(L('Recorrido'), dist[0], dist[1])}${kpi(L('Altitud máx.'), alt, au)}${kpi(L('Batería usada'), Number.isFinite(used) ? String(Math.round(used)) : '—', Number.isFinite(used) ? '%' : '')}</dl>
    <details class="more-data"><summary><span>${L('Más datos')}</span>${flIcon('caret', 12)}</summary><dl class="more-grid">
      ${more(L('Vel. máx.'), esc(fmtSpeed(d.max_speed_ms)))}${more(L('Muestras'), (Number(d.samples) || m.n).toLocaleString(LOCALE))}${more(L('Frecuencia'), m.hz ? L('{hz} Hz', { hz: fmtNum(m.hz, m.hz % 1 ? 1 : 0) }) : '—')}${more(L('Antigüedad máx.'), peak)}${more(L('Fuente'), esc(d.source || '—'))}
    </dl></details>` : ''}`;
}
// Downloads: real links with type and size (no programmatic double download). The menu is a disclosure, not an ARIA menu.
function downloadsHtml(d) {
  const files = d.files_data || [];
  const kinds = [['pdf', 'PDF', L('Informe PDF')], ['geojson', 'GEO', L('Ruta GeoJSON')], ['csv', 'CSV', L('Telemetría CSV')], ['json', 'JSON', L('Datos JSON')], ['video-clean', 'MP4', L('Vídeo limpio')], ['video-hud', 'MP4', L('Vídeo con HUD')]];
  const rows = kinds.map(([k, ext, name]) => {
    const f = files.find((x) => x.kind === k); if (!f) return '';
    const fname = k === 'json' ? f.name : `${d.id}-${f.name}`; // every flight has a report.pdf and a clean.mp4: the id tells them apart on disk
    return `<a class="dl-row" href="/api/file/${encodeURIComponent(d.id)}/${attr(k)}" download="${attr(fname)}"><span class="ext">${ext}</span><span class="dl-name"><b>${name}</b><small>${esc(fname)}</small></span><span class="fsize">${fmtBytes(f.size)}</span></a>`;
  }).join('');
  const hasVideo = files.some((f) => f.kind === 'video-clean' || f.kind === 'video-hud');
  const note = rows && !hasVideo ? `<p class="dl-note">${L('El MP4 se genera en la app después del vuelo.')}</p>` : '';
  return `<div class="dl" id="dl"><button type="button" class="btn" id="dl-btn" aria-expanded="false" aria-controls="dl-panel"${rows ? '' : ' disabled'}>${flIcon('down', 14)}<span>${L('Descargar')}</span>${flIcon('caret', 12)}</button>
    <div class="dl-panel hidden" id="dl-panel" role="group" aria-label="${attr(L('Archivos del vuelo'))}">${rows || `<p class="dl-note">${L('Sin archivos descargables.')}</p>`}${note}</div></div>`;
}
const videoKind = (d) => {
  const vs = d.videos || [], clean = vs.some((v) => v.kind === 'video-clean'), hud = vs.some((v) => v.kind === 'video-hud');
  return (!state.videoHud || !hud) && clean ? 'video-clean' : (hud ? 'video-hud' : 'video-clean');
};
const videoUrl = (d) => `/api/file/${encodeURIComponent(d.id)}/${videoKind(d)}`;
// Photos and sightings captured while this mission was flying (needs the media list; empty when it is not available).
function flightMedia(d) {
  const items = (state.media && state.media.items) || [], s = Number(d.start), dur = Number(d.duration_s) || 0;
  if (!(s > 946684800) || !(dur > 0)) return [];
  return items.filter((i) => (i.kind === 'photo' || i.kind === 'sighting') && Number.isFinite(i.time) && i.time >= s - 1 && i.time <= s + dur + 1 && (!i.mission_id || i.mission_id === d.id))
    .map((i) => ({ t: Math.max(0, Math.min(dur, i.time - s)), item: i })).sort((a, b) => a.t - b.t);
}
const durChip = (s) => (s < 60 ? L('{n} s', { n: Math.max(1, Math.round(s)) }) : fclock(s));
const STORY_MEDIA_MAX = 12;
function storyItems(d) {
  const m = flightModel(d), items = [], tk = m.events.find((e) => e.kind === 'takeoff'), ld = m.events.find((e) => e.kind === 'landing');
  items.push({ t: tk ? tk.t : 0, ord: 0, kind: 'takeoff', label: tk ? L('Despegue') : L('Inicio'), note: '' });
  m.incs.slice(0, 12).forEach((e) => items.push({ t: e.a, ord: 1, kind: 'inc', code: e.code, label: e.label, note: '', chip: e.b > e.a ? durChip(e.b - e.a) : '' }));
  m.gaps.filter((g) => !m.incs.some((e) => g.a < e.b + 1 && g.b > e.a - 1)).slice(0, 6)
    .forEach((g) => items.push({ t: g.a, ord: 1, kind: 'gap', label: L('Hueco en las muestras'), note: '', chip: durChip(g.b - g.a) }));
  (FL.media || []).slice(0, STORY_MEDIA_MAX).forEach((it) => {
    const i = it.item, photo = i.kind === 'photo';
    items.push({ t: it.t, ord: 1, kind: photo ? 'photo' : 'sighting', label: photo ? L('Foto') : L('Avistamiento'), note: photo ? '' : [i.model, confPct(i)].filter(Boolean).join(' · '), thumb: i.thumb_url || '' });
  });
  items.push({ t: ld ? ld.t : m.trunc ? m.last : m.dur, ord: 2, kind: 'landing', label: ld ? L('Aterrizaje') : m.trunc ? L('Último dato') : L('Fin'), note: '' });
  return items.sort((a, b) => a.t - b.t || a.ord - b.ord);
}
function storyListHtml(items) {
  const dot = (it) => (it.kind === 'inc' ? incidentIcon(it.code, 13) : flIcon(it.kind === 'takeoff' ? 'takeoff' : it.kind === 'landing' ? 'landing' : it.kind, 13));
  const more = (FL.media || []).length - STORY_MEDIA_MAX;
  return `<ol class="tl${FL.m.dur >= 3600 ? ' long' : ''}">${items.map((it, i) => `<li><button type="button" class="tl-item tl-${it.kind}" data-t="${it.t}" data-i="${i}"><span class="tl-dot" aria-hidden="true">${dot(it)}</span><span class="tl-time">${fclock(it.t)}</span><span class="tl-main"><b>${esc(it.label)}</b>${it.note ? `<small>${esc(it.note)}</small>` : ''}</span>${it.chip ? `<span class="tl-chip">${esc(it.chip)}</span>` : ''}${it.thumb ? `<img class="tl-thumb" src="${attr(it.thumb)}" alt="" loading="lazy" decoding="async">` : ''}</button></li>`).join('')}</ol>`
    + (more > 0 ? `<p class="tl-more"><a class="link-btn" href="#/galeria">${L('y {n} más en la galería', { n: more })}</a></p>` : '');
}
// (Re)paints the story list and the "which step is now" bookkeeping; used at render time and when the media list arrives.
function paintStory(d) {
  const wrap = $('#story-wrap'); if (!wrap) return;
  const items = storyItems(d);
  wrap.innerHTML = storyListHtml(items);
  const count = $('#story-count'); if (count) count.textContent = L('{n} eventos', { n: items.length });
  FL.story = { times: items.map((it) => it.t), els: $$('.tl-item', wrap), idx: -2 };
  storyHook(state.cursor);
}
function storyHook(t) {
  const st = FL.story; if (!st) return;
  let idx = -1; for (let i = 0; i < st.times.length; i++) { if (st.times[i] <= t + 0.001) idx = i; else break; }
  if (idx === st.idx) return;
  st.idx = idx;
  st.els.forEach((el, i) => { const on = i === idx; el.classList.toggle('is-now', on); if (on) el.setAttribute('aria-current', 'step'); else el.removeAttribute('aria-current'); });
  const wrap = $('#story-wrap'), cur = st.els[idx];
  if (wrap && cur && wrap.scrollHeight > wrap.clientHeight + 2) { // keep the current step in view without moving the page
    const a = cur.getBoundingClientRect().top - wrap.getBoundingClientRect().top + wrap.scrollTop, b = a + cur.offsetHeight;
    if (a < wrap.scrollTop) wrap.scrollTop = a; else if (b > wrap.scrollTop + wrap.clientHeight) wrap.scrollTop = b - wrap.clientHeight;
  }
}
// Scrub to a moment and, when a video clip covers it, play from there (not from the very end, which would restart).
function storyGo(t) {
  setCursor(t, 'story');
  const v = FL.video;
  if (v && !FL.videoBad && t < FL.m.dur - 1 && !(Number.isFinite(FL.clipDur) && t > FL.clipDur - 0.5)) { flushSeek(); if (!state.playing) playFlight(); }
}
function readoutHtml(d) {
  const ro = (cls, label) => `<div><dt>${label}</dt><dd class="${cls}">—</dd></div>`;
  return `<section class="card readout" aria-labelledby="ro-h"><div class="card-head"><h2 id="ro-h">${L('Instante seleccionado')}</h2><span class="meta"><span class="js-time">${fclock(state.cursor)}</span> / ${fclock(d.duration_s)}</span></div>
    <div class="big-time js-time" aria-hidden="true">${fclock(state.cursor)}</div>
    <div class="ro-sub mono">t = <span class="js-tsec">${fmtNum(state.cursor, 1)}</span> s</div>
    <dl class="ro-grid">${ro('js-cur-alt', L('Altitud'))}${ro('js-cur-speed', L('Velocidad'))}${ro('js-cur-batt', L('Batería'))}${ro('js-cur-age', L('Antigüedad'))}</dl>
    <div class="ro-cmp hidden" id="ro-cmp"><div class="ro-cmp-h"><i aria-hidden="true"></i><span>${L('Comparado con')} <b id="ro-cmp-name"></b></span></div><dl class="ro-grid">${ro('js-cmp-alt', L('Altitud'))}${ro('js-cmp-speed', L('Velocidad'))}${ro('js-cmp-batt', L('Batería'))}</dl></div>
    <div class="ro-status js-cur-status hidden" role="status"><span class="st-ico"></span><span class="st-txt"></span></div>
    ${mapModel(d).n ? `<div class="ro-coord"><span class="mono js-coord">—</span><button type="button" class="btn sm ghost" id="copy-coord" aria-label="${attr(L('Copiar coordenada'))}">${flIcon('copy', 13)}<span>${L('Copiar')}</span></button></div>` : ''}
  </section>`;
}
// Mobile: compact cursor HUD pinned under the top bar (CSS shows it only on narrow screens). Decorative duplicate of the readout.
function hudHtml() {
  const it = (cls, label) => `<span class="hud-i"><i>${label}</i><b class="${cls}">—</b></span>`;
  return `<div class="fl-hud" aria-hidden="true"><b class="hud-t js-time">${fclock(state.cursor)}</b>${it('js-cur-alt', L('Alt.'))}${it('js-cur-speed', L('Vel.'))}${it('js-cur-batt', L('Bat.'))}${it('js-cur-age', L('Ant.'))}<span class="hud-st js-cur-status hidden"><span class="st-ico"></span><span class="st-txt"></span></span></div>`;
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text); return true; } catch (e) { /* insecure origin (LAN http): fall back */ }
  const ta = document.createElement('textarea'); ta.value = text; ta.setAttribute('readonly', ''); ta.className = 'sr-only';
  document.body.appendChild(ta); ta.select(); let ok = false;
  try { ok = document.execCommand('copy'); } catch (e) { ok = false; }
  ta.remove(); return ok;
}

// All missions, unfiltered: used to resolve "latest" and to fill the compare list, whatever the history filters are.
// Only load the first page before drawing a flight. Older flights are opt-in
// so a large cloud archive never blocks playback or the telemetry controls.
async function comparisonPage(offset = 0) {
  const data = await api('/api/missions?limit=200&offset=' + offset, { silent: true });
  const missions = data.missions || [];
  return { missions, total: Number(data.total ?? data.filtered?.missions ?? data.stored) || missions.length };
}
async function comparisonIndex(gen) {
  if (state.allMissions && Date.now() - state.allMissionsAt < 15000) return state.allMissions;
  const { missions, total } = await comparisonPage();
  if (gen === state.renderGen) {
    state.allMissions = missions;
    state.allMissionsAt = Date.now();
    state.compareOffset = missions.length;
    state.compareTotal = total;
  }
  return missions;
}
function comparisonLabel(m) {
  return [flightName(m.title), fmtStamp(m.start), m.source, clock(m.duration_s)].filter(Boolean).join(' · ');
}
function bindComparisonPages(d) {
  const more = $('#cmp-more'), picker = $('#compare-select');
  if (!more || !picker) return;
  const status = $('#cmp-progress');
  const gen = state.renderGen;
  more.onclick = async () => {
    const offset = state.compareOffset;
    more.disabled = true;
    more.textContent = L('Cargando…');
    try {
      const { missions, total } = await comparisonPage(offset);
      if (gen !== state.renderGen || !picker.isConnected || !state.allMissions) return;
      const seen = new Set(Array.from(picker.options, (opt) => opt.value));
      for (const m of missions) {
        if (m.id === d.id || seen.has(m.id)) continue;
        seen.add(m.id);
        state.allMissions.push(m);
        picker.add(new Option(comparisonLabel(m), m.id));
      }
      state.compareOffset += missions.length;
      state.compareTotal = total;
      more.classList.toggle('hidden', !missions.length || state.compareOffset >= total);
      status.textContent = plural(total, '{shown} de {n} vuelo cargado', '{shown} de {n} vuelos cargados', { shown: Math.min(total, state.compareOffset) });
      picker.focus({ preventScroll: true });
    } catch (e) {
      if (gen === state.renderGen && state.session) toast(errorCopy(e), 'warn');
    } finally {
      more.disabled = false;
      more.textContent = L('Cargar más');
    }
  };
}
const PLAY_ICONS = '<svg class="i-play" viewBox="0 0 24 24" width="20" height="20" aria-hidden="true" focusable="false"><path d="M7 4.5v15l12.5-7.5z" fill="currentColor"/></svg><svg class="i-pause" viewBox="0 0 24 24" width="20" height="20" aria-hidden="true" focusable="false"><path d="M6.5 4.5h4v15h-4zM13.5 4.5h4v15h-4z" fill="currentColor"/></svg>';
// Sticky transport: play/pause, time, scrubber with incident bands + event ticks + video clip range behind it, speed.
function transportHtml(d) {
  const m = flightModel(d), dur = Math.max(m.dur, 0.001);
  const bands = m.incs.map((e) => `<i class="band" data-l="${pctOf(e.a, dur).toFixed(3)}" data-w="${Math.max(0.3, pctOf(e.b, dur) - pctOf(e.a, dur)).toFixed(3)}"></i>`).join('');
  const ticks = m.events.map((e) => `<i class="evline" data-l="${pctOf(e.t, dur).toFixed(3)}"></i>`).join('');
  const step = m.dur < 20 ? '0.1' : '1';
  return `<div class="transport" id="transport" role="group" aria-label="${attr(L('Reproductor del vuelo'))}">
    <button class="tp-play" id="play-btn" type="button" aria-pressed="false" aria-label="${attr(L('Reproducir'))}">${PLAY_ICONS}</button>
    <div class="tp-time mono"><b class="js-time">${fclock(state.cursor)}</b><span> / ${fclock(m.dur)}</span></div>
    <div class="scrub" id="scrub">
      <div class="scrub-track" aria-hidden="true"><i class="scrub-fill" id="scrub-fill"></i>${bands}${ticks}<i class="scrub-clip hidden" id="scrub-clip" title="${attr(L('Tramo con vídeo'))}"></i></div>
      <i class="scrub-head" id="scrub-head" aria-hidden="true"></i>
      <input id="cursor-slider" type="range" min="0" max="${m.dur}" step="${step}" value="${state.cursor}" aria-label="${attr(L('Posición en el vuelo'))}" aria-valuetext="${attr(L('{a} de {b}', { a: fclock(state.cursor), b: fclock(m.dur) }))}">
    </div>
    <span class="tp-clip hidden" id="clip-chip" role="status">${L('Fuera del clip')}</span>
    <div class="seg tp-rates" id="tp-rates" role="group" aria-label="${attr(L('Velocidad de reproducción'))}"></div>
  </div>`;
}
async function renderMission() {
  const gen = ++state.renderGen;
  navActive('flight'); setCrumb([L('Historial'), L('Vuelo')]); // before any early return, whatever the history filter is
  const hash = location.hash.replace(/^#\/?/, '');
  const qi = hash.indexOf('?'), pathPart = qi < 0 ? hash : hash.slice(0, qi), deepRaw = new URLSearchParams(qi < 0 ? '' : hash.slice(qi + 1)).get('t');
  const parts = pathPart.split('/'); let requested = '';
  try { requested = parts[1] ? decodeURIComponent(parts[1]) : ''; } catch (e) { throw apiError('not_found', 404, 'not_found'); } // a malformed id is a flight that does not exist
  const back = `<a class="link-btn back-link" href="#/">${L('← Volver al historial')}</a>`;
  let id = requested || state.currentId, all = state.missions;
  if (!id || !state.allMissions || Date.now() - state.allMissionsAt >= 15000) {
    try { all = await comparisonIndex(gen); } catch (e) { if (!id) throw e; all = state.missions; }
    if (gen !== state.renderGen) return;
  } else all = state.allMissions;
  if (!id) { const pick = all.find((m) => m.has_gps) || all[0]; id = pick && pick.id; } // latest, never filtered
  if (!id) { $('#view').innerHTML = `${back}<div class="card empty-card" role="status"><span class="empty-ico" aria-hidden="true">${flIcon('takeoff', 22)}</span><h2>${L('Todavía no hay vuelos')}</h2><p class="sub">${L('Cuando Cometa guarde un vuelo, aparecerá aquí con su recorrido y su telemetría.')}</p><a class="btn" href="#/">${L('Ir al historial')}</a></div>`; return; }
  const d = await fetchDetail(id);
  if (gen !== state.renderGen) return;
  const changed = state.currentId !== d.id || !state.detail || state.detail.id !== d.id;
  const fresh = !FL.root || !FL.root.isConnected;
  stopPlay();
  state.detail = d; state.currentId = d.id; if (!state.rate) state.rate = 1;
  const deep = deepRaw !== null && deepRaw !== '' && Number.isFinite(Number(deepRaw)) && (fresh || FL.hash !== hash) ? Number(deepRaw) : null;
  if (changed) { state.compareId = ''; state.compareDetail = null; }
  if (state.pendingCursor !== null || deep !== null) {
    state.cursor = Math.max(0, Math.min(Number(d.duration_s) || 0, state.pendingCursor !== null ? Number(state.pendingCursor) || 0 : deep));
    state.pendingCursor = null;
  } else if (changed) state.cursor = 0;
  if (state.compareId && (!state.compareDetail || state.compareDetail.id === d.id)) {
    if (state.compareId === d.id) { state.compareId = ''; state.compareDetail = null; }
    else {
      const compareId = state.compareId;
      try {
        const other = await fetchDetail(compareId);
        if (gen === state.renderGen && state.compareId === compareId) state.compareDetail = other;
      } catch {
        if (gen === state.renderGen && state.compareId === compareId) { state.compareId = ''; state.compareDetail = null; }
      }
    }
  }
  if (gen !== state.renderGen) return;
  const cmp = state.compareId && state.compareDetail && state.compareDetail.id !== d.id ? state.compareDetail : null;
  if (!cmp) { state.compareId = ''; state.compareDetail = null; }
  FL.hooks.length = 0; flightPrepare(d, cmp); FL.hash = hash; FL.map = null; FL.story = null; FL.media = flightMedia(d);
  setCrumb([L('Historial'), flightRef(d.title)]); setDocTitle(flightRef(d.title)); setTop();
  stopLive();
  const view = $('#view');
  const videos = d.videos || [];
  const hasClean = videos.some((v) => v.kind === 'video-clean'), hasHud = videos.some((v) => v.kind === 'video-hud'), hasVideo = hasClean || hasHud;
  const mm = mapModel(d), m = flightModel(d);
  const videoCard = hasVideo ? `<section class="card video-card"><div class="card-head"><h2>${L('Vídeo')}</h2>
    ${(hasClean && hasHud) ? `<div class="seg" id="hud-seg" role="group" aria-label="${attr(L('Versión del vídeo'))}"><button type="button" data-hud="0" aria-pressed="${!state.videoHud}" class="${!state.videoHud ? 'on' : ''}">${L('Limpia')}</button><button type="button" data-hud="1" aria-pressed="${state.videoHud}" class="${state.videoHud ? 'on' : ''}">HUD</button></div>` : `<span class="meta">${esc(d.source)}</span>`}</div>
    <div class="video-wrap"><video id="mission-video" aria-label="${attr(L('Vídeo del vuelo'))}" controls playsinline preload="metadata" src="${attr(videoUrl(d))}"></video><div class="clip-out hidden" id="clip-out" role="status">${L('Fuera del clip')}</div></div></section>` : '';
  const modeNames = { route: L('Ruta'), alt: L('Altitud'), speed: L('Velocidad'), batt: L('Batería') };
  const modeSeg = mm.n ? `<div class="seg map-modes" id="map-modes" role="group" aria-label="${attr(L('Colorear la ruta por'))}">${MAP_MODES.map((k) => {
    const ok = k === 'route' || (mm.timed && m.lanes[k].count > 1 && m.lanes[k].max > m.lanes[k].min);
    return `<button type="button" data-mode="${k}" aria-pressed="${FL.mapMode === k && ok}" class="${FL.mapMode === k && ok ? 'on' : ''}"${ok ? '' : ' disabled'}>${modeNames[k]}</button>`;
  }).join('')}</div>` : '';
  const none = (title, text) => `<section class="card gps-card" role="status"><span class="gps-ico" aria-hidden="true">${flIcon('pin', 22)}</span><div class="gps-none"><b>${title}</b><p>${text}</p></div></section>`;
  const mapCard = !m.n ? none(L('Sin telemetría'), L('Este vuelo no guardó telemetría: no hay recorrido, altitud ni batería.'))
    : !mm.n ? none(L('Sin pista GPS'), L('Este vuelo no tiene posición GPS registrada.'))
    : `<section class="card map-card"><div class="card-head"><h2>${L('Recorrido')}</h2>${modeSeg}</div>
    <div class="map-box" id="map-wrap"><div class="map-canvas" id="map-canvas"></div><div class="map-key hidden" id="map-key"></div></div></section>`;
  const usedW = FL.plotW;
  const cmpList = all.filter((x) => x.id !== d.id);
  if (cmp && !cmpList.some((x) => x.id === cmp.id)) cmpList.push({ id: cmp.id, title: cmp.title, start: cmp.start, duration_s: cmp.duration_s });
  const compareSel = `<div class="compare-bar"><label for="compare-select">${L('Comparar con…')}</label><select id="compare-select" class="sort-select" aria-label="${attr(L('Comparar con otra misión'))}"><option value="">${L('Elegir misión…')}</option>${cmpList.map((x) => `<option value="${attr(x.id)}" ${state.compareId === x.id ? 'selected' : ''}>${esc(comparisonLabel(x))}</option>`).join('')}</select>
    ${state.compareOffset < state.compareTotal ? `<button type="button" class="btn sm ghost" id="cmp-more">${L('Cargar más')}</button>` : ''}
    <span id="cmp-progress" class="sr-only" role="status"></span>
    <button type="button" class="btn sm ghost${cmp ? '' : ' hidden'}" id="cmp-clear">${L('Quitar comparación')}</button>
    <span class="cmp-legend${cmp ? '' : ' hidden'}" id="cmp-legend"><span class="cmp-chip base"><i aria-hidden="true"></i><span>${esc(flightRef(d.title))}</span></span><span class="cmp-chip" id="cmp-chip"><i aria-hidden="true"></i><span>${cmp ? esc(L('vs {title} · {date}', { title: flightName(cmp.title), date: fmtStamp(cmp.start) })) : ''}</span></span></span></div>`;
  const hasLane = (k) => m.lanes[k].count > 0;
  if (!hasLane(FL.lane)) FL.lane = LANE_KEYS.find(hasLane) || FL.lane;
  const laneTabs = `<div class="seg lane-tabs" id="lane-tabs" role="group" aria-label="${attr(L('Carril de telemetría'))}">${[['alt', L('Altitud')], ['speed', L('Velocidad')], ['batt', L('Batería')], ['age', L('Antigüedad')]].map(([k, n]) => `<button type="button" data-lane="${k}" aria-pressed="${FL.lane === k}" class="${FL.lane === k ? 'on' : ''}"${hasLane(k) ? '' : ' disabled'}>${n}</button>`).join('')}</div>`;
  const teleCard = `<section class="card tele"><div class="card-head"><h2>${L('Telemetría')}</h2><span class="meta">${esc(samplesLine(d))}</span></div>
    ${m.trunc ? `<p class="tele-note" role="status">${L('Mostrando las primeras {n} de {total} muestras', { n: m.n.toLocaleString(LOCALE), total: (Number(d.samples) || m.n).toLocaleString(LOCALE) })}</p>` : ''}
    <div class="tele-bar">${compareSel}${laneTabs}</div>
    <div id="strip-wrap">${stripHtml(d, cmp)}</div></section>`;
  const storyCard = `<section class="card story-card" id="story-card"><div class="card-head"><h2>${L('Historia del vuelo')}</h2><span class="meta" id="story-count"></span></div><div id="story-wrap"></div></section>`;
  const body = (main, side) => `<div class="layout fl-body"><div class="stack">${main}</div><div class="stack fl-side">${side}</div></div>`;
  view.innerHTML = (m.n
    ? `${hudHtml()}${back}${flightHeadHtml(d)}<div class="fl-media${hasVideo ? '' : ' solo'}${mm.n ? '' : ' nogps'}">${videoCard}${mapCard}</div>${body(teleCard, readoutHtml(d) + storyCard)}`
    : back + flightHeadHtml(d) + body(videoCard + mapCard, storyCard)) + transportHtml(d);
  if (state.cloud) {
    const remove = document.createElement('button');
    remove.type = 'button';
    remove.className = 'btn sm ghost';
    remove.textContent = L('Eliminar vuelo de la nube');
    remove.classList.add('delete-copy');
    remove.onclick = () => {
      stopPlay();
      confirmDialog({
        title: L('Eliminar vuelo de la nube'),
        message: flightName(d.title) + ' · ' + fmtStamp(d.start) + '\n' +
          L('Se borrarán el vuelo, los informes y los vídeos de la nube. Las fotos, los avistamientos y los archivos locales se conservan.'),
        confirmLabel: L('Eliminar de la nube'),
        onConfirm: async () => {
          await api('/api/missions/' + encodeURIComponent(d.id), { method: 'DELETE', headers: { 'X-Cometa-Delete': d.id } });
          invalidateLibrary();
          state.missions = state.missions.filter((mission) => mission.id !== d.id);
          if (state.currentId === d.id) {
            state.currentId = state.compareId = '';
            state.detail = null;
          }
          if (remove.isConnected) location.hash = '#/';
        },
      });
    };
    view.querySelector('.back-link')?.after(remove);
  }
  applyBars(view); applyFlightPos(view);
  FL.root = $('#transport');
  bindFlightVideo($('#mission-video'));
  renderRates(); measureFlight();
  if (Math.abs(FL.plotW - usedW) >= 24 && $('#strip-wrap .strip')) rebuildStrip();
  buildMap(true);
  cacheFlightNodes();
  FL.hooks.push(storyHook);
  cmpUi(); paintStory(d);
  bindMission(d);
  paintCursor();
  clipUi(); syncPlayUi(); balanceFlight();
  loadFlightMedia(gen, d);
}
// The media list is optional and late: the story and the map markers gain the photos/sightings of this flight when it arrives.
async function loadFlightMedia(gen, d) {
  try {
    await loadMedia({ silent: true });
  } catch (e) { return; }
  if (gen !== state.renderGen || FL.d !== d) return;
  const next = flightMedia(d);
  if (next.length === (FL.media || []).length && next.every((x, i) => x.item.id === FL.media[i].item.id)) return;
  FL.media = next; paintStory(d); buildMap(true); balanceFlight();
}
let comparisonSeq = 0;
async function setCompare(id) {
  const seq = ++comparisonSeq, base = state.detail, gen = state.renderGen;
  const picker = $('#compare-select'), status = $('#cmp-progress');
  if (!base || FL.d !== base || !picker) return;
  const current = () => seq === comparisonSeq && state.renderGen === gen && FL.d === base && picker.isConnected;
  if (status) status.textContent = id ? L('Cargando…') : '';
  picker.setAttribute('aria-busy', 'true');
  try {
    const comparison = id ? await fetchDetail(id) : null;
    if (!current()) return;
    state.compareId = id;
    state.compareDetail = comparison;
    flightPrepare(base, comparison);
    rebuildStrip();
    if (status) status.textContent = comparison ? comparisonLabel(comparison) : L('Quitar comparación');
  } catch (e) {
    if (!current()) return;
    picker.value = state.compareId;
    toast(L('No se pudo cargar la misión'), 'warn');
    if (status) status.textContent = errorCopy(e);
  } finally {
    if (current()) picker.removeAttribute('aria-busy');
  }
}
function bindMission(d) {
  const slider = $('#cursor-slider');
  if (slider) {
    slider.addEventListener('input', () => setCursor(Number(slider.value), 'slider'));
    slider.addEventListener('keydown', (ev) => { seekKey(ev, true); });
  }
  const tp = $('#transport');
  if (tp) tp.addEventListener('click', (ev) => {
    const rb = ev.target.closest('#tp-rates button'); if (rb) { setRate(Number(rb.dataset.rate)); return; }
    if (ev.target.closest('#play-btn')) togglePlay();
  });
  const wrap = $('#strip-wrap');
  if (wrap) {
    const seekAt = (ev) => { if (!FL.drag) return; setCursor(((ev.clientX - FL.drag.left) / Math.max(1, FL.drag.w)) * FL.geo.dur, 'chart'); };
    wrap.addEventListener('pointerdown', (ev) => {
      const plots = ev.target.closest('#strip-plots'); if (!plots || (ev.pointerType === 'mouse' && ev.button !== 0)) return;
      const layer = $('.cur-layer', plots); if (!layer) return;
      const r = layer.getBoundingClientRect(); FL.drag = { id: ev.pointerId, left: r.left, w: r.width };
      try { plots.setPointerCapture(ev.pointerId); } catch (e) { /* ignore */ }
      seekAt(ev);
    });
    wrap.addEventListener('pointermove', (ev) => { if (FL.drag && FL.drag.id === ev.pointerId) seekAt(ev); });
    const end = (ev) => { if (FL.drag && FL.drag.id === ev.pointerId) FL.drag = null; };
    wrap.addEventListener('pointerup', end); wrap.addEventListener('pointercancel', end); wrap.addEventListener('lostpointercapture', end);
    wrap.addEventListener('keydown', (ev) => { if (ev.target.id === 'strip-plots') seekKey(ev, true); });
    wrap.addEventListener('click', (ev) => {
      const b = ev.target.closest('.band-tag, .ev-tick'); if (!b) return;
      setCursor(Number(b.dataset.seek), 'user');
    });
  }
  const tabs = $('#lane-tabs');
  if (tabs) tabs.addEventListener('click', (ev) => {
    const b = ev.target.closest('button[data-lane]'); if (!b) return;
    FL.lane = b.dataset.lane;
    $$('button', tabs).forEach((x) => { const on = x === b; x.classList.toggle('on', on); x.setAttribute('aria-pressed', String(on)); });
    const strip = $('#strip'); if (strip) strip.dataset.lane = FL.lane;
    measureFlight(); paintCursor();
  });
  bindComparisonPages(d);
  const cmpSel = $('#compare-select');
  if (cmpSel) cmpSel.onchange = () => setCompare(cmpSel.value);
  const cmpClear = $('#cmp-clear');
  if (cmpClear) cmpClear.onclick = () => { if (cmpSel) cmpSel.value = ''; setCompare(''); focusById('compare-select'); };
  bindFlightHead(d);
  bindFlightMap();
  if (FL.ro) FL.ro.disconnect();
  if ('ResizeObserver' in window) {
    FL.ro = new ResizeObserver(() => { if (FL.roRaf) return; FL.roRaf = requestAnimationFrame(() => { FL.roRaf = 0; if (FL.root && FL.root.isConnected) flightResized(); }); });
    ['#strip-wrap', '#scrub', '#map-wrap'].forEach((s) => { const el = $(s); if (el) FL.ro.observe(el); });
  }
}
// Header, downloads, readout, story and video-version switch.
function bindFlightHead(d) {
  const jump = (el) => { if (el && Number.isFinite(Number(el.dataset.t))) setCursor(Number(el.dataset.t), 'story'); };
  const go = $('#v-go'); if (go) go.onclick = () => jump(go);
  const peak = $('#peak-go'); if (peak) peak.onclick = () => jump(peak);
  const sc = $('#story-card'); if (sc) sc.addEventListener('click', (ev) => { const b = ev.target.closest('.tl-item'); if (b) storyGo(Number(b.dataset.t)); });
  const copy = $('#copy-coord');
  if (copy) copy.onclick = async () => {
    const s = sampleAt(d, state.cursor);
    if (!s || !Number.isFinite(s.lat) || !Number.isFinite(s.lon)) { toast(L('No se pudo copiar'), 'warn'); return; }
    toast(await copyText(`${Number(s.lat).toFixed(5)}, ${Number(s.lon).toFixed(5)}`) ? L('Coordenadas copiadas') : L('No se pudo copiar'), 'ok');
  };
  // Downloads disclosure: closes on Escape, on outside click and when focus leaves; a real <a download> per file.
  const btn = $('#dl-btn'), panel = $('#dl-panel'), box = $('#dl');
  if (btn && panel) {
    const set = (open) => { panel.classList.toggle('hidden', !open); btn.setAttribute('aria-expanded', String(open)); };
    btn.onclick = () => set(panel.classList.contains('hidden'));
    box.addEventListener('keydown', (ev) => { if (ev.key === 'Escape' && !panel.classList.contains('hidden')) { ev.stopPropagation(); set(false); btn.focus(); } });
    box.addEventListener('focusout', (ev) => { if (ev.relatedTarget && !box.contains(ev.relatedTarget)) set(false); });
    panel.addEventListener('click', (ev) => { if (ev.target.closest('a')) setTimeout(() => set(false), 0); });
    if (FL.dlOutside) document.removeEventListener('pointerdown', FL.dlOutside);
    FL.dlOutside = (ev) => { if (!box.isConnected) { document.removeEventListener('pointerdown', FL.dlOutside); return; } if (!box.contains(ev.target)) set(false); };
    document.addEventListener('pointerdown', FL.dlOutside);
  }
  const seg = $('#hud-seg');
  if (seg) $$('button', seg).forEach((b) => b.onclick = () => swapVideo(b.dataset.hud === '1'));
}
// Clean <-> HUD video without re-rendering the view: same clip time, same play state.
function swapVideo(hud) {
  const v = FL.video, d = state.detail; if (!v || !d || state.videoHud === hud) return;
  state.videoHud = hud;
  $$('#hud-seg button').forEach((x) => { const on = (x.dataset.hud === '1') === hud; x.classList.toggle('on', on); x.setAttribute('aria-pressed', String(on)); });
  const was = state.playing && FL.mode === 'video';
  stopFollow(); FL.videoBad = false; FL.clipDur = NaN; FL.userSeekAt = performance.now();
  v.src = videoUrl(d); v.load();
  if (was) v.addEventListener('loadedmetadata', () => { const p = v.play(); if (p && p.catch) p.catch(() => {}); }, { once: true });
  renderRates();
}
// Map: hover/drag with a mouse moves the shared cursor to the nearest sample; a tap does too; pins and colour modes.
function bindFlightMap() {
  const box = $('#map-wrap');
  const modes = $('#map-modes');
  if (modes) modes.addEventListener('click', (ev) => {
    const b = ev.target.closest('button[data-mode]'); if (!b || b.disabled) return;
    FL.mapMode = b.dataset.mode;
    $$('button', modes).forEach((x) => { const on = x === b; x.classList.toggle('on', on); x.setAttribute('aria-pressed', String(on)); });
    buildMap(true);
  });
  if (!box) return;
  const at = (ev) => { const t = mapNearest(ev); if (t !== null) setCursor(t, 'map'); };
  box.addEventListener('pointermove', (ev) => { if ((ev.pointerType === 'mouse' || ev.pointerType === 'pen') && (ev.buttons === 1 || !state.playing)) at(ev); });
  box.addEventListener('pointerdown', (ev) => { if (!ev.target.closest('.mp-pin')) at(ev); });
  box.addEventListener('click', (ev) => { const p = ev.target.closest('.mp-pin'); if (p) setCursor(Number(p.dataset.t), 'story'); });
  // The pin under the mouse goes on top so its callout is never cut by a neighbour (not for the focused one: moving it would drop focus).
  box.addEventListener('pointerover', (ev) => { const p = ev.target.closest('.mp-pin'); if (p && p.nextElementSibling && p !== document.activeElement) p.parentNode.appendChild(p); });
  box.addEventListener('keydown', (ev) => {
    const p = ev.target.closest && ev.target.closest('.mp-pin');
    if (p && (ev.key === 'Enter' || ev.key === ' ')) { ev.preventDefault(); setCursor(Number(p.dataset.t), 'story'); }
  });
}

// ---------------------------------------------------------------------------
// Galería de medios (vídeos, fotos y avistamientos).
// ---------------------------------------------------------------------------
let mediaPending = null;
async function loadMedia({ silent = false } = {}) {
  if (state.media && Date.now() - state.mediaAt < 10000) return state.media;
  if (mediaPending) return mediaPending;
  const request = api('/api/media', { silent }).then((media) => {
    if (mediaPending === request) {
      state.media = media;
      state.mediaAt = Date.now();
    }
    return media;
  }).finally(() => { if (mediaPending === request) mediaPending = null; });
  mediaPending = request;
  return request;
}
// The API replaces items on refresh. Index only searched records and let
// an old index disappear with its response, including after sign-out.
const mediaText = new WeakMap();
function mediaSearchText(item) {
  if (mediaText.has(item)) return mediaText.get(item);
  const title = item.title || item.mission;
  const d = new Date(item.time * 1000);
  const date = Number.isFinite(item.time) && item.time >= 946684800 && Number.isFinite(d.getTime())
    ? [d.getDate(), d.getMonth() + 1, d.getFullYear()].map((v) => String(v).padStart(2, '0')).join('.') : '';
  const text = foldText([title, flightName(title), flightRef(title), item.model, item.source, item.name, fmtStamp(item.time), date].join(' '));
  mediaText.set(item, text);
  return text;
}
function filteredMedia() {
  const items = (state.media && state.media.items) || [];
  const g = state.galleryFilter;
  const now = Date.now() / 1000;
  const query = foldText(g.q);
  const words = query.split(/\s+/).filter(Boolean);
  const date = query && foldText(dateQuery(query));
  return items.filter((i) => {
    if (g.days && !(Number.isFinite(i.time) && i.time >= now - g.days * 86400)) return false;
    if (g.source && i.source !== g.source) return false;
    if (query) {
      const hay = mediaSearchText(i);
      if (!hay.includes(date) && !words.every((word) => hay.includes(word))) return false;
    }
    return true;
  });
}
function mediaSources() {
  const set = new Set();
  for (const i of (state.media && state.media.items) || []) if (i.source) set.add(i.source);
  return Array.from(set).sort();
}
function emptyShelf(kind) {
  if (kind === 'video') return L('Todavía no hay vídeos de misión. Cuando la app grabe un vuelo aparecerá aquí.');
  if (kind === 'photo') return L('Todavía no hay fotos. Pulsa P en la cabina para guardar una.');
  return L('Todavía no hay avistamientos guardados. La visión los archiva cuando detecta fauna.');
}
// ---- Gallery: one chronological stream, day headers, kind filter, lazy video frames ----------------------------
let galleryKind = 'all', galleryIO = null, reviewWeak = false;
const GAL_KINDS = ['all', 'video', 'photo', 'sighting'];
const galKindLabel = (k) => ({ all: L('Todo'), video: L('Vídeos'), photo: L('Fotos'), sighting: L('Avistamientos') }[k]);
const GAL_ICON = {
  play: '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false"><path d="M3 1.8v8.4L10.2 6z" fill="currentColor"/></svg>',
  prev: '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M7.5 2 3.5 6l4 4"/></svg>',
  next: '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 2 8.5 6l-4 4"/></svg>',
  down: '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M6 1.5v6.2M3.2 5.2 6 8l2.8-2.8M2 10.4h8"/></svg>',
  pin: '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M6 11s3.4-3.2 3.4-5.6a3.4 3.4 0 0 0-6.8 0C2.6 7.8 6 11 6 11Z"/><circle cx="6" cy="5.4" r="1.1"/></svg>',
  route: '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="2.6" cy="9" r="1.2"/><circle cx="9.4" cy="3" r="1.2"/><path d="M3.8 9H7a1.8 1.8 0 0 0 0-3.6H5A1.8 1.8 0 0 1 5 3h3.2"/></svg>',
  empty: '<svg viewBox="0 0 24 24" width="28" height="28" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4.5" width="18" height="15" rx="2"/><path d="m3 15.5 5-4.5 4 3.5 3-2.5 6 5"/><circle cx="16.5" cy="9" r="1.5"/></svg>',
};
const fmtHour = (t) => {
  if (!Number.isFinite(t) || t < 946684800) return '—';
  try { return new Intl.DateTimeFormat(LOCALE, { hour: '2-digit', minute: '2-digit' }).format(new Date(t * 1000)); } catch (e) { return '—'; }
};
// Day bucket for the stream headers: "Hoy", "Ayer", "18 dic" (year only when it is not this year).
function galDay(t) {
  if (!Number.isFinite(t) || t < 946684800) return { key: 'none', label: L('Sin fecha') };
  const d = new Date(t * 1000), now = new Date();
  const diff = Math.round((new Date(now.getFullYear(), now.getMonth(), now.getDate()) - new Date(d.getFullYear(), d.getMonth(), d.getDate())) / 86400000);
  let label;
  if (diff === 0) label = L('Hoy');
  else if (diff === 1) label = L('Ayer');
  else {
    const o = d.getFullYear() === now.getFullYear() ? { day: 'numeric', month: 'short' } : { day: 'numeric', month: 'short', year: 'numeric' };
    try { label = new Intl.DateTimeFormat(LOCALE, o).format(d).replace(/\./g, ''); } catch (e) { label = d.toDateString(); }
  }
  return { key: `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`, label };
}
const confPct = (i) => (Number.isFinite(i.confidence) ? `${Math.round(i.confidence * 100)} %` : '');
function videoCardHtml(i, cls = '') {
  const variants = Array.isArray(i.variants) && i.variants.length ? i.variants : [{ kind: 'video-clean', url: i.url }];
  const hud = variants.some((v) => v.kind === 'video-hud'), clean = variants.some((v) => v.kind !== 'video-hud');
  const tags = `<span class="tag">${[hud ? 'HUD' : '', clean ? L('Limpio') : ''].filter(Boolean).join(' · ')}</span>`;
  const title = flightName(i.title) || L('Vídeo');
  const label = L('Vídeo: {title}, {when}, {dur}', { title, when: fmtStamp(i.time), dur: clock(i.duration_s) });
  return `<button type="button" class="gal-card${cls}" data-kind="video" data-media="${attr(i.id)}" aria-haspopup="dialog" aria-label="${attr(label)}"><span class="gal-thumb"><video muted playsinline preload="none" disablepictureinpicture tabindex="-1" aria-hidden="true" data-src="${attr(variants[0].url)}#t=1"></video><span class="play" aria-hidden="true">${GAL_ICON.play}</span><span class="tags" aria-hidden="true">${tags}</span><span class="duration" aria-hidden="true">${clock(i.duration_s)}</span></span><span class="gal-meta"><b>${esc(title)}</b><span>${fmtHour(i.time)} · ${esc(i.source || '—')}</span></span></button>`;
}
function photoCardHtml(i, cls = '') {
  const title = flightName(i.mission) || L('Foto');
  const label = L('Foto: {title}, {when}', { title, when: fmtStamp(i.time) });
  return `<button type="button" class="gal-card${cls}" data-kind="photo" data-media="${attr(i.id)}" aria-haspopup="dialog" aria-label="${attr(label)}"><span class="gal-thumb"><img src="${attr(i.thumb_url || i.url)}" alt="" loading="lazy" decoding="async"></span><span class="gal-meta"><b>${esc(title)}</b><span>${fmtHour(i.time)}${i.source ? ' · ' + esc(i.source) : ''}</span></span></button>`;
}
function sightingCardHtml(i, cls = '') {
  const conf = confPct(i), title = flightName(i.mission) || L('Avistamiento');
  const label = L('Avistamiento: {title}, {conf}, {when}', { title, conf: conf || '—', when: fmtStamp(i.time) });
  return `<button type="button" class="gal-card${cls}" data-kind="sighting" data-media="${attr(i.id)}" aria-haspopup="dialog" aria-label="${attr(label)}"><span class="gal-thumb"><img src="${attr(i.thumb_url || i.url)}" alt="" loading="lazy" decoding="async"><span class="tags" aria-hidden="true"><span class="tag hot">${L('Avistamiento')}</span></span>${conf ? `<span class="badge" aria-hidden="true">${conf}</span>` : ''}</span><span class="gal-meta"><b>${esc(title)}</b><span>${fmtHour(i.time)}${i.model ? ' · ' + esc(i.model) : ''}</span></span></button>`;
}
const GAL_CARD = { video: videoCardHtml, photo: photoCardHtml, sighting: sightingCardHtml };
// Items after range + source filters, newest first. galleryList() additionally applies the kind segment (the lightbox walks this list).
function galleryBase() { return filteredMedia().sort((a, b) => (Number(b.time) || 0) - (Number(a.time) || 0)); }
function nearThreshold(item) {
  if (item.kind !== 'sighting' || !Number.isFinite(item.confidence) || !Number.isFinite(item.threshold)) return false;
  const gap = item.confidence - item.threshold;
  return gap >= -1e-6 && gap <= 0.100001;
}
function galleryList(base = galleryBase()) {
  if (reviewWeak) return base.filter(nearThreshold);
  return galleryKind === 'all' ? base : base.filter((i) => i.kind === galleryKind);
}
// Video cards paint a real frame: the <video> gets its src only when the card nears the viewport (preload none -> metadata).
function lazyFrames(root) {
  if (galleryIO) { galleryIO.disconnect(); galleryIO = null; }
  const vids = $$('video[data-src]', root);
  const load = (v) => {
    const th = v.closest('.gal-thumb');
    v.addEventListener('loadeddata', () => { if (th) th.classList.add('has-frame'); }, { once: true });
    v.preload = 'metadata'; v.src = v.dataset.src; v.removeAttribute('data-src');
  };
  if (!('IntersectionObserver' in window)) { vids.forEach(load); return; }
  galleryIO = new IntersectionObserver((entries, observer) => {
    if (observer !== galleryIO || !root.isConnected) return;
    for (const e of entries) if (e.isIntersecting && root.contains(e.target)) { observer.unobserve(e.target); load(e.target); }
  }, { rootMargin: '320px 0px' });
  vids.forEach((v) => galleryIO.observe(v));
}
function galleryStreamHtml(base, items) {
  if (!items.length) {
    const total = ((state.media && state.media.items) || []).length;
    if (reviewWeak || (galleryKind !== 'all' && base.length)) {
      const title = reviewWeak ? L('No hay avistamientos cerca del umbral.') : emptyShelf(galleryKind);
      return `<div class="empty gal-reset" role="status"><h2>${esc(title)}</h2><button class="btn" type="button" id="gal-show-all">${L('Ver todos los medios')}</button></div>`;
    }
    const g = state.galleryFilter;
    if (total && g.q) {
      return `<div class="card empty-card" role="status"><span class="empty-ico">${GAL_ICON.empty}</span><h2>${L('Nada coincide con la búsqueda')}</h2><p class="sub">${L('Busca por misión, especie o fuente.')}</p><button type="button" class="btn" id="gal-clear-q">${L('Quitar filtro')}</button></div>`;
    }
    if (total && (g.days || g.source)) {
      return `<div class="card empty-card" role="status"><span class="empty-ico">${GAL_ICON.empty}</span><h2>${L('Nada en este rango')}</h2><p class="sub">${L('Hay medios fuera de los filtros activos. Amplía el rango o quita la fuente.')}</p><button type="button" class="btn" id="gal-widen">${L(g.source ? 'Limpiar filtros' : 'Ver todo el historial')}</button></div>`;
    }
    return `<div class="card empty-card" role="status"><span class="empty-ico">${GAL_ICON.empty}</span><h2>${L('Todavía no hay medios')}</h2><p class="sub">${state.cloud ? L('En la nube, los vídeos, fotos y avistamientos son opcionales: solo aparecen los que la app haya subido.') : L('Cuando Cometa grabe un vuelo, guarde una foto o archive un avistamiento, aparecerá aquí.')}</p></div>`;
  }
  const days = [];
  for (const i of items) {
    const d = galDay(i.time), last = days[days.length - 1];
    if (last && last.key === d.key) last.items.push(i); else days.push({ key: d.key, label: d.label, items: [i] });
  }
  // On phones the grid has 2 columns and videos take both: an odd photo/sighting left over spans the row instead of leaving a hole.
  for (const d of days) { const flat = d.items.filter((i) => i.kind !== 'video'); if (flat.length % 2) d.solo = flat[flat.length - 1]; }
  return days.map((d, n) => `<section class="gal-day n${Math.min(d.items.length, 5)}" aria-labelledby="gal-day-${n}"><div class="gal-day-head"><h2 id="gal-day-${n}">${esc(d.label)}</h2><span class="meta">${plural(d.items.length, '{n} archivo', '{n} archivos')}</span></div><div class="gal-grid">${d.items.map((i) => (GAL_CARD[i.kind] || photoCardHtml)(i, i === d.solo ? ' solo' : '')).join('')}</div></section>`).join('');
}
function paintGallery(base = galleryBase(), limit = 120) {
  const host = $('#gallery-stream'); if (!host) return;
  const items = galleryList(base);
  host.innerHTML = galleryStreamHtml(base, items.slice(0, limit));
  const reset = $('#gal-show-all');
  if (reset) reset.onclick = () => {
    reviewWeak = false;
    galleryKind = 'all';
    if (!base.length) resetFilters('gallery', 0);
    renderGallery(true);
  };
  if (items.length > limit) {
    const more = document.createElement('button');
    more.type = 'button';
    more.className = 'btn gallery-more';
    more.textContent = `${L('Cargar más')} · ${limit} / ${items.length}`;
    more.onclick = () => {
      const y = window.scrollY;
      paintGallery(base, limit + 120);
      window.scrollTo(0, y);
      $$('.gal-card', host)[limit]?.focus();
    };
    host.append(more);
  }
  const live = $('#gallery-live'); if (live) live.textContent = plural(items.length, '{n} elemento', '{n} elementos') + ' · ' + galKindLabel(galleryKind);
  host.onclick = (ev) => { const c = ev.target.closest('.gal-card'); if (c) openMedia(c.dataset.media); };
  const clearQ = $('#gal-clear-q'); if (clearQ) clearQ.onclick = () => { state.galleryFilter.q = ''; syncSearch(); renderGallery(true); };
  const widen = $('#gal-widen'); if (widen) widen.onclick = () => { resetFilters('gallery', 0); renderGallery(true); };
  const broken = L('Imagen no disponible');
  $$('.gal-thumb img', host).forEach((img) => img.addEventListener('error', () => { const th = img.closest('.gal-thumb'); if (th) { th.dataset.broken = broken; th.classList.add('broken'); } }, { once: true }));
  lazyFrames(host);
}
async function renderGallery(quiet = false) {
  const gen = ++state.renderGen;
  navActive('gallery'); setCrumb([L('Galería')]); setTop();
  stopLive(); stopPlay();
  const a = document.activeElement, focusId = a && a.id && $('#view') && $('#view').contains(a) ? a.id : '';
  try { await loadMedia(); } catch (e) {
    if (e.message === 'unauthorized') return true;
    if (gen !== state.renderGen) return false;
    showError(e, L('No se pudo cargar la galería ahora mismo.'), () => { state.media = null; return renderGallery(); });
    return false;
  }
  if (gen !== state.renderGen) return false;
  const view = $('#view');
  view.classList.toggle('quiet', quiet);
  const g = state.galleryFilter, base = galleryBase();
  const counts = { all: base.length, video: 0, photo: 0, sighting: 0 };
  for (const i of base) if (counts[i.kind] != null) counts[i.kind]++;
  const reviewCount = base.filter(nearThreshold).length;
  const range = g.days ? L('últimos {n} días', { n: g.days }) : L('todo');
  const srcSel = `<select id="gallery-source" class="source-select source-desktop" aria-label="${L('Filtrar por fuente')}"><option value="">${L('Todas las fuentes')}</option>${mediaSources().map((src) => `<option value="${attr(src)}"${g.source === src ? ' selected' : ''}>${esc(src)}</option>`).join('')}</select>`;
  const kinds = GAL_KINDS.map((k) => `<button type="button" class="gal-kind${k === galleryKind ? ' on' : ''}" id="gal-kind-${k}" data-kind="${k}" aria-pressed="${k === galleryKind}"><span>${galKindLabel(k)}</span><b>${counts[k]}</b></button>`).join('');
  view.innerHTML = `<div class="row-head"><div><h1>${L('Galería')}</h1><p class="sub">${plural(counts.all, '{n} archivo', '{n} archivos')} · ${range}</p></div>
    <div class="row-actions">${daysSeg('gallery-days', g.days)}${srcSel}${filtersButton(activeFilters('gallery').length)}</div></div>
    ${filterChips('gallery')}
    <div class="gallery-controls">
      <div class="gal-kinds" role="group" aria-label="${L('Tipo de medio')}">${kinds}</div>
      <label class="review-filter"><input id="review-weak" type="checkbox" ${reviewWeak ? 'checked' : ''}>
        <span>${L('Revisar avistamientos hasta 10 puntos sobre el umbral')}</span><b>${reviewCount}</b>
      </label>
    </div>
    <p class="sr-only" id="gallery-live" role="status"></p>
    <div id="gallery-stream"></div>`;
  paintGallery(base);
  $('#review-weak').onchange = (event) => {
    reviewWeak = event.target.checked;
    galleryKind = reviewWeak ? 'sighting' : 'all';
    renderGallery(true);
  };
  const seg = $('#gallery-days');
  if (seg) $$('button', seg).forEach((b) => b.onclick = () => { state.galleryFilter.days = Number(b.dataset.days) || 0; renderGallery(true); });
  const srcPick = $('#gallery-source'); if (srcPick) srcPick.onchange = () => { state.galleryFilter.source = srcPick.value; renderGallery(true); };
  const fb = $('#open-filters'); if (fb) fb.onclick = () => openFilterSheet('gallery');
  bindFilterChips(view, 'gallery');
  $$('.gal-kind', view).forEach((b) => b.onclick = () => {
    galleryKind = b.dataset.kind;
    if (reviewWeak) { reviewWeak = false; renderGallery(true); return; }
    $$('.gal-kind', view).forEach((x) => { const on = x === b; x.classList.toggle('on', on); x.setAttribute('aria-pressed', String(on)); });
    paintGallery(base);
  });
  if (focusId) focusById(focusId);
  if (quiet && document.activeElement === document.body) focusView();
  return true;
}
function findMedia(id) { return ((state.media && state.media.items) || []).find((i) => i.id === id) || null; }
// Seconds into the flight at which a photo or sighting was taken, or null when the mission or the time cannot be resolved.
async function flightOffset(item) {
  if (!item.mission_id || item.kind === 'video' || !Number.isFinite(item.time)) return null;
  const find = () => state.missions.find((x) => x.id === item.mission_id);
  let m = find();
  if (!m && !state.missions.length) { try { await loadList(); } catch (e) { /* link falls back to the plain flight */ } m = find(); }
  if (!m) { try { m = await fetchDetail(item.mission_id, { silent: true }); } catch (e) { m = null; } }
  if (!m || !Number.isFinite(m.start)) return null;
  const t = item.time - m.start, dur = Number(m.duration_s);
  if (!(dur > 0) || t < 0 || t > dur + 1) return null;
  return Math.min(Math.floor(t), Math.floor(dur));
}
function metaRow(label, value) { return `<div><span>${label}</span><b>${esc(value)}</b></div>`; }
// Download name: "<mission id>-<file name>" so files from different flights never collide (no double prefix).
function dlName(item, name) {
  const id = String(item.mission_id || '').replace(/[\\/:*?"<>|]/g, '_');
  return !id || String(name).includes(id) ? name : `${id}-${name}`;
}
function openMedia(id, opts = {}) {
  const item = findMedia(id); if (!item) return;
  const list = opts.list || galleryList();
  let idx = list.findIndex((i) => i.id === item.id);
  if (idx < 0) { list.push(item); idx = list.length - 1; }
  if (!state.mediaOpen || state.mediaOpen.id !== item.id) state.videoVariant = opts.keepVariant ? state.videoVariant : 0;
  state.mediaOpen = item;
  releaseModalVideo();
  const body = $('#media-modal-body');
  let title = L('Detalle'), eyebrow = '', media = '', meta = '', variantSeg = '', actions = '', download = '';
  const missionLink = item.mission_id ? `<a class="btn primary" href="#/vuelo/${encodeURIComponent(item.mission_id)}" id="media-vuelo">${GAL_ICON.route}<span>${L('Abrir vuelo')}</span></a>` : '';
  if (item.kind === 'video') {
    eyebrow = L('Vídeo'); title = flightName(item.title) || L('Vídeo');
    const variants = (item.variants && item.variants.length) ? item.variants : [{ kind: 'video-clean', url: item.url, name: item.name, size: item.size }];
    if (state.videoVariant >= variants.length) state.videoVariant = 0;
    const v = variants[state.videoVariant];
    variantSeg = variants.length > 1 ? `<div class="seg" id="variant-seg" role="group" aria-label="${L('Versión del vídeo')}">${variants.map((x, i) => `<button type="button" data-variant="${i}" aria-pressed="${i === state.videoVariant}" class="${i === state.videoVariant ? 'on' : ''}">${x.kind === 'video-hud' ? 'HUD' : L('Limpio')}</button>`).join('')}</div>` : '';
    media = `<div class="modal-media"><video id="modal-video" controls playsinline preload="metadata" src="${attr(v.url)}"></video></div>`;
    meta = `<div class="modal-meta">${metaRow(L('Fecha'), fmtDate({ start: item.time, date: '' }))}${metaRow(L('Duración'), clock(item.duration_s))}${metaRow(L('Tamaño'), fmtBytes(v.size || item.size || 0))}${metaRow(L('Misión'), flightRef(item.title) || '—')}${metaRow(L('Fuente'), item.source || '—')}${metaRow(L('Archivo'), v.name || '—')}</div>`;
    actions = missionLink;
    download = `<a class="btn ghost" href="${attr(v.url)}" download="${attr(dlName(item, v.name || 'video.mp4'))}">${GAL_ICON.down}<span>${L('Descargar original')}</span></a>`;
  } else if (item.kind === 'photo') {
    eyebrow = L('Foto'); title = flightName(item.mission) || L('Foto');
    media = `<div class="modal-media"><img src="${attr(item.url)}" alt="${esc(L('Foto del {stamp}', { stamp: fmtStamp(item.time) }))}"></div>`;
    meta = `<div class="modal-meta">${metaRow(L('Fecha'), fmtDate({ start: item.time, date: '' }))}${metaRow(L('Misión'), flightRef(item.mission) || '—')}${metaRow(L('Tamaño'), fmtBytes(item.size || 0))}${metaRow(L('Archivo'), item.name || '—')}${metaRow(L('Fuente'), item.source || '—')}</div>`;
    actions = missionLink;
    download = `<a class="btn ghost" href="${attr(item.url)}" download="${attr(dlName(item, item.name || 'foto.png'))}">${GAL_ICON.down}<span>${L('Descargar original')}</span></a>`;
  } else {
    eyebrow = L('Avistamiento'); title = flightName(item.mission) || item.model || L('Avistamiento');
    const hasCoords = Number.isFinite(item.lat) && Number.isFinite(item.lon);
    const coords = hasCoords ? `${Number(item.lat).toFixed(5)}, ${Number(item.lon).toFixed(5)}` : L('Sin coordenada');
    const thr = Number.isFinite(item.threshold) ? `${Math.round(item.threshold * 100)} %` : '—';
    media = `<div class="modal-media"><img src="${attr(item.url)}" alt="${esc(L('Avistamiento del {stamp}', { stamp: fmtStamp(item.time) }))}"></div>`;
    meta = `<div class="modal-meta">${metaRow(L('Fecha'), fmtStamp(item.time))}${metaRow(L('Modelo'), item.model || '—')}${metaRow(L('Confianza'), confPct(item) || '—')}${metaRow(L('Umbral'), thr)}${metaRow(L('Fuente'), item.source || '—')}${metaRow(L('Origen'), { auto: L('Automático'), manual: L('Manual') }[item.origin] || item.origin || '—')}${metaRow(L('Coordenada'), coords)}${metaRow(L('Altura'), Number.isFinite(item.height_m) ? fmtAlt(item.height_m) : '—')}${metaRow(L('Misión'), flightRef(item.mission) || L('Sin misión'))}</div>`;
    actions = missionLink + (hasCoords ? `<button class="btn ghost" id="copy-coords" type="button">${GAL_ICON.pin}<span>${L('Copiar coordenada')}</span></button>` : '');
    download = `<a class="btn ghost" href="${attr(item.url)}" download="${attr(dlName(item, (item.name || 'avistamiento') + '.png'))}">${GAL_ICON.down}<span>${L('Descargar original')}</span></a>`;
  }
  if (state.cloud) actions += '<button type="button" class="btn ghost" id="media-remove">' + L('Eliminar de la nube') + '</button>';
  const n = list.length;
  const nav = n > 1 ? `<div class="media-nav"><button class="btn ghost sm" id="media-prev" type="button" aria-label="${L('Anterior')}">${GAL_ICON.prev}</button><span class="media-count" aria-hidden="true">${idx + 1} / ${n}</span><button class="btn ghost sm" id="media-next" type="button" aria-label="${L('Siguiente')}">${GAL_ICON.next}</button></div>` : '';
  body.innerHTML = `<div class="modal-head"><div class="modal-title"><span class="eyebrow">${esc(eyebrow)}${n > 1 ? `<span class="eyebrow-n" aria-hidden="true"> · ${idx + 1} / ${n}</span>` : ''}</span><h2 id="media-title">${esc(title)}</h2></div><div class="modal-tools">${nav}<button class="modal-close" id="media-close" type="button" aria-label="${L('Cerrar')}">×</button></div></div>${variantSeg}${media}${meta}<div class="modal-actions">${actions}${download}</div>`;
  const remove = $('#media-remove');
  if (remove) remove.onclick = () => {
    $('#modal-video')?.pause();
    const message = item.kind === 'video' ? L('Se eliminarán todas las versiones del vídeo de la nube.') : L('Se eliminará esta imagen de la nube.');
    confirmDialog({
      title: L('Eliminar de la nube'),
      message: title + '\n' + message + ' ' + L('El original local se conserva.'),
      confirmLabel: L('Eliminar de la nube'),
      onConfirm: async () => {
        await api('/api/media?id=' + encodeURIComponent(item.id), { method: 'DELETE', headers: { 'X-Cometa-Delete': item.id } });
        invalidateLibrary();
        if (remove.isConnected) {
          closeModal();
          await route({ focus: false });
        }
      },
    });
  };
  const live = $('#media-live'); if (live) live.textContent = `${idx + 1} / ${n}: ${title}`;
  const modal = $('#media-modal');
  if (modal.classList.contains('hidden')) state.focusReturn = document.activeElement;
  modal.classList.remove('hidden');
  const focusTarget = opts.focus ? $(opts.focus) : $('#media-close');
  if (focusTarget) focusTarget.focus();
  $('#media-close').onclick = () => closeModal();
  const vuelo = $('#media-vuelo');
  if (vuelo) {
    vuelo.onclick = () => closeModal();
    flightOffset(item).then((t) => {
      if (t == null || !state.mediaOpen || state.mediaOpen.id !== item.id) return;
      const a = $('#media-vuelo'); if (!a) return;
      a.href = `#/vuelo/${encodeURIComponent(item.mission_id)}?t=${t}`;
      const lab = $('span', a); if (lab) lab.textContent = L('Abrir vuelo en {t}', { t: clock(t) });
    }).catch(() => {});
  }
  const step = (dir) => {
    if (n < 2) return;
    const target = list[(idx + dir + n) % n];
    if (target) openMedia(target.id, { list, focus: dir > 0 ? '#media-next' : '#media-prev' });
  };
  const prev = $('#media-prev'), next = $('#media-next');
  if (prev) prev.onclick = () => step(-1);
  if (next) next.onclick = () => step(1);
  const copy = $('#copy-coords');
  if (copy) {
    copy.onclick = async () => {
      const text = `${Number(item.lat).toFixed(5)}, ${Number(item.lon).toFixed(5)}`;
      try { await navigator.clipboard.writeText(text); toast(L('Coordenada copiada'), 'ok'); } catch (e) { toast(L('No se pudo copiar la coordenada'), 'warn'); }
    };
  }
  $$('#variant-seg button').forEach((b) => b.onclick = () => {
    const cur = $('#modal-video'), resume = cur ? { t: cur.currentTime, play: !cur.paused } : null;
    state.videoVariant = Number(b.dataset.variant) || 0;
    openMedia(id, { list, keepVariant: true, focus: `#variant-seg [data-variant="${state.videoVariant}"]` });
    const nv = $('#modal-video');
    if (nv && resume && resume.t > 0) nv.addEventListener('loadedmetadata', () => { try { nv.currentTime = resume.t; if (resume.play) nv.play().catch(() => {}); } catch (e) {} }, { once: true });
  });
  const shown = $('.modal-media img, .modal-media video');
  shown.addEventListener('error', () => {
    // Closing the dialog empties the video on purpose; that is not a failure.
    if (shown.isConnected && shown.getAttribute('src')) shown.parentElement.innerHTML = `<div class="empty" role="status">${shown.tagName === 'VIDEO' ? videoFailText(shown) : L('No se pudo cargar la imagen')}</div>`;
  }, { once: true });
}
function releaseModalVideo() {
  const v = $('#modal-video');
  if (v) { try { v.pause(); v.removeAttribute('src'); v.load(); } catch (e) {} }
}
function closeModal() {
  releaseModalVideo();
  const m = $('#media-modal'); if (m) { const wasOpen = !m.classList.contains('hidden'); m.classList.add('hidden'); if (wasOpen && state.focusReturn && state.focusReturn.focus) state.focusReturn.focus(); }
  state.focusReturn = null;
  state.mediaOpen = null;
  $('#media-modal-body')?.replaceChildren();
}
function openFilterSheet(target) {
  state.sheet.target = target;
  const f = target === 'gallery' ? state.galleryFilter : state.filter;
  state.sheet.days = f.days; state.sheet.source = f.source;
  state.sheet.focusReturn = document.activeElement;
  renderSheet();
  $('#filter-sheet').classList.remove('hidden');
  const on = $('#sheet-days button.on'); if (on) on.focus();
}
function closeFilterSheet() {
  const s = $('#filter-sheet'); if (!s) return;
  const wasOpen = !s.classList.contains('hidden');
  s.classList.add('hidden');
  if (wasOpen && state.sheet.focusReturn && state.sheet.focusReturn.focus) state.sheet.focusReturn.focus();
  state.sheet.focusReturn = null;
}
function renderSheet() {
  const sc = $('#sheet-days');
  if (sc) $$('button', sc).forEach((b) => { b.classList.toggle('on', Number(b.dataset.days) === state.sheet.days); b.onclick = () => { state.sheet.days = Number(b.dataset.days) || 0; renderSheet(); }; });
  const names = state.sheet.target === 'gallery' ? mediaSources() : state.sources.map((s) => s.name);
  const el = $('#sheet-sources');
  if (el) {
    el.innerHTML = [`<button type="button" data-source="" class="${!state.sheet.source ? 'on' : ''}">${L('Todas')}</button>`].concat(names.map((n) => `<button type="button" data-source="${attr(n)}" class="${state.sheet.source === n ? 'on' : ''}">${esc(n)}</button>`)).join('');
    $$('button', el).forEach((b) => b.onclick = () => { state.sheet.source = b.dataset.source; renderSheet(); });
  }
}
function applyFilterSheet() {
  const f = state.sheet.target === 'gallery' ? state.galleryFilter : state.filter;
  f.days = state.sheet.days; f.source = state.sheet.source;
  const target = state.sheet.target;
  closeFilterSheet();
  if (target === 'gallery') renderGallery(true); else refreshHistory();
}
// Highlight a mission everywhere it appears (tile, table row, mobile row). Bound once on #view (see bindChrome).
function highlightMission(id) {
  const view = $('#view'); if (!view) return;
  $$('[data-mission].is-hl', view).forEach((el) => el.classList.remove('is-hl'));
  if (id) $$(`[data-mission="${CSS.escape(id)}"]`, view).forEach((el) => el.classList.add('is-hl'));
}
const LIVE_TTL_MS = 8000;
let livePending = null;
function clearLiveCard(card) {
  delete card.dataset.expiresAt;
  card.className = 'live-off';
  card.innerHTML = `<span class="live-dot off" aria-hidden="true"></span>${L('Sin cabina en vivo')}`;
}
async function refreshLiveCard() {
  const card = $('#live-card');
  if (!card || document.hidden || !onHistoryRoute()) return;
  // Background tabs throttle timers. Clear stale values before waiting for a read.
  if (Number(card.dataset.expiresAt) <= Date.now()) clearLiveCard(card);
  if (livePending === card) return;
  livePending = card;
  let live = null;
  try { live = await api('/api/live'); } catch (e) { live = null; }
  if (livePending === card) livePending = null;
  const el = $('#live-card');
  if (el !== card || !onHistoryRoute()) return;
  // Only fresh data whose stage is not "off" earns the full cockpit card; otherwise a compact one-line row.
  const elapsed = live && Number.isFinite(live.updated) ? Date.now() / 1000 - live.updated : Infinity;
  const expiresAt = (live?.updated || 0) * 1000 + LIVE_TTL_MS;
  clearTimeout(state.liveExpiry);
  if (!Number.isFinite(elapsed) || elapsed < -2 || expiresAt <= Date.now() || !live.stage || live.stage === 'off') {
    clearLiveCard(el);
    return;
  }
  el.dataset.expiresAt = String(expiresAt);
  state.liveExpiry = setTimeout(() => {
    if ($('#live-card') === el && Number(el.dataset.expiresAt) === expiresAt) clearLiveCard(el);
  }, Math.max(0, expiresAt - Date.now()));
  const demo = live.stage === 'demo';
  const linkLabel = { good: L('Bueno'), fair: L('Regular'), poor: L('Malo'), unknown: L('Sin datos'), off: L('Sin enlace') }[live.link] || '—';
  const windNote = { limit: L('límite'), advisory: L('aviso') }[live.weather];
  const wind = Number.isFinite(live.wind_ms) ? `${live.wind_ms} m/s${windNote ? ` · ${windNote}` : ''}` : (live.weather === 'off' ? L('Apagado') : L('Sin datos'));
  // The desktop sends state tokens plus a label already translated into ITS language: build the text here, in the browser's.
  const enaireText = { unchecked: L('Sin comprobar'), review: L('Revisar'), published: L('Zona publicada'), incomplete: L('Capa incompleta') }[live.enaire];
  const enaire = live.enaire === 'off' ? L('Apagado') : (enaireText || (live.enaire_label ? L(String(live.enaire_label)) : L('Sin comprobar')));
  const stage = live.stage === 'live' ? L('Enlace activo') : L('Sin enlace con el dron');
  const battery = Number.isFinite(live.battery) ? Math.max(0, Math.min(100, Math.round(live.battery))) : null;
  const age = Math.max(0, Math.round(elapsed));
  const method = demo ? '' : ({ ble: 'Bluetooth', wifi: 'Wi-Fi', udp: 'UDP', crsf: 'ExpressLRS', mavlink: 'MAVLink', msp: 'Betaflight' }[String(live.method || '').toLowerCase()] || '');
  const stageLine = demo ? method : `${stage}${method ? ' · ' + method : ''}`;
  el.className = 'card live-card';
  el.innerHTML = `<div class="card-head"><h2>${L('Cabina en vivo')}</h2>${demo ? `<span class="chip sim">${L('Simulación')}</span>` : `<span class="meta">${L('solo lectura')}</span>`}</div>
    ${stageLine ? `<p class="live-stage"><span class="live-dot ${attr(live.stage)}" aria-hidden="true"></span>${esc(stageLine)}</p>` : ''}
    <div class="live-grid">
      <div><span>${L('Batería')}</span><b>${battery !== null ? `<span class="live-batt"><i><b data-w="${battery}"></b></i>${battery} %</span>` : '—'}</b></div>
      <div><span>${L('Enlace')}</span><b>${esc(linkLabel)}</b></div>
      <div><span>${L('Viento')}</span><b>${esc(wind)}</b></div>
      <div><span>ENAIRE</span><b>${esc(enaire)}</b></div>
    </div>
    <p class="live-foot"><span>${L('Actualizado hace {n} s', { n: age })}</span><span>${L('Sin controles de vuelo')}</span></p>`;
  applyBars(el);
}
function stopLive() {
  clearInterval(state.liveTimer);
  clearTimeout(state.liveExpiry);
  state.liveTimer = state.liveExpiry = 0;
}
function startLive() {
  stopLive();
  refreshLiveCard();
  state.liveTimer = setInterval(() => {
    if (document.hidden) return; // paused while the tab is hidden; visibilitychange refreshes on return
    if (onHistoryRoute()) refreshLiveCard(); else stopLive();
  }, 3000);
}
const MQ_DRAWER = matchMedia('(max-width: 900px)');
// Off-canvas at this width: Tab and screen readers only reach the side that is on screen.
function openDrawer(open) {
  const side = $('#side'), had = side.contains(document.activeElement);
  side.classList.toggle('open', open);
  side.inert = MQ_DRAWER.matches && !open;
  $('.main').inert = $('.mobile-nav').inert = open;
  $('#drawer-backdrop').classList.toggle('hidden', !open);
  $('#menu-btn').setAttribute('aria-expanded', String(open));
  if (open) $('.nav-link', side).focus(); else if (had && side.inert) $('#menu-btn').focus();
}
MQ_DRAWER.addEventListener('change', () => openDrawer(false));

const fmtDayY = (t) => {
  if (!Number.isFinite(t) || t < 946684800) return '—';
  try { return new Intl.DateTimeFormat(LOCALE, { day: 'numeric', month: 'short', year: 'numeric' }).format(new Date(t * 1000)).replace(/\./g, ''); } catch (e) { return '—'; }
};
// Linked devices (cloud only). The owner can unlink any of them, e.g. a lost computer.
function deviceListHtml(devices, failed) {
  const linkBtn = `<a class="btn sm" href="/device">${L('Vincular un equipo')}</a>`;
  if (failed) return `<div class="empty" role="alert">${L('No se pudo cargar la lista de equipos.')}<br><br><button class="btn sm" id="devices-retry" type="button">${L('Reintentar')}</button></div>`;
  if (!devices.length) return `<div class="empty">${L('Todavía no hay equipos vinculados. En Cometa, abre Ajustes › Panel web y nube, pulsa «Vincular este equipo» y escribe su código en la página de vinculación.')}</div><div class="account-actions">${linkBtn}</div>`;
  const now = Date.now() / 1000;
  const rows = devices.map((d) => {
    const seen = Number(d.last_seen) > 0 ? fmtRel(Number(d.last_seen)) : L('Sin actividad aún');
    const exp = Number(d.expires_at), expired = Number.isFinite(exp) && exp > 0 && exp < now;
    return `<li class="dev-row"><span class="dev-ico" aria-hidden="true">${icon('host', 16)}</span><div class="dev-main"><b>${esc(d.name || L('Equipo'))}</b>
      <dl class="dev-meta"><div><dt>${L('Última sincronización')}</dt><dd>${d.last_sync ? esc(fmtRel(Number(d.last_sync))) : '—'}</dd></div><div><dt>${L('Visto')}</dt><dd>${esc(seen)}</dd></div><div><dt>${L('Vinculado')}</dt><dd>${esc(fmtDayY(Number(d.created_at)))}</dd></div><div><dt>${expired ? L('Acceso caducado') : L('Acceso hasta')}</dt><dd>${esc(fmtDayY(exp))}</dd></div></dl><button class="btn sm danger" type="button" data-unlink="${attr(d.id)}" data-name="${attr(d.name || L('Equipo'))}">${L('Desvincular')}</button></div></li>`;
  }).join('');
  return `<ul class="dev-list">${rows}</ul><div class="account-actions">${linkBtn}</div>`;
}
// Storage split by type from the media list (real sizes); "rest" is whatever the quota holds beyond those files.
function storageSplit(used, limit) {
  const sums = { video: 0, photo: 0, sighting: 0 };
  for (const i of (state.media && state.media.items) || []) if (sums[i.kind] != null) sums[i.kind] += Number(i.size) || 0;
  const media = sums.video + sums.photo + sums.sighting;
  if (!(used > 0) || !(limit > 0) || media <= 0 || media > used) return '';
  const parts = [['video', L('Vídeos'), sums.video], ['photo', L('Fotos'), sums.photo], ['sighting', L('Avistamientos'), sums.sighting], ['rest', L('Historial y otros'), used - media]].filter((p) => p[2] > 0);
  const segs = parts.map((p) => `<i class="seg-${p[0]}" data-w="${Math.max(0.6, (p[2] / limit) * 100).toFixed(2)}"></i>`).join('');
  const legend = parts.map((p) => `<li class="seg-${p[0]}"><span>${p[1]}</span><b>${fmtBytes(p[2])}</b></li>`).join('');
  return { segs, legend: `<ul class="quota-split">${legend}</ul>` };
}
async function renderAccount() {
  const gen = ++state.renderGen;
  navActive('account'); setCrumb([L('Cuenta'), L('Nube y seguridad')]); setTop(); stopLive(); stopPlay();
  const s = state.session || {};
  const cloud = !!(s.cloud || s.scope === 'cloud');
  const local = !!s.local;
  let devices = null, devicesFailed = false;
  if (cloud) {
    const [d] = await Promise.all([
      api('/api/devices', { silent: true }).then((r) => ({ ok: true, list: Array.isArray(r && r.devices) ? r.devices : [] }), (e) => (e.message === 'unauthorized' ? { gone: true } : { ok: false })),
      loadMedia().catch(() => null),
    ]);
    if (d.gone || gen !== state.renderGen) return;
    if (d.ok) { devices = d.list; state.devices = devices; updateNetChip(); } else devicesFailed = true;
  }
  const user = s.user || {};
  const host = location.host || '127.0.0.1';
  const scopeLabel = { local: L('Solo este equipo'), lan: L('Red local'), tailscale: 'Tailscale' }[s.scope] || L('Panel local');
  const name = cloud ? (user.name || user.email || L('Cuenta en la nube')) : (local ? L('El equipo local') : (s.device || L('Dispositivo emparejado')));
  const account = cloud ? (user.email || '') : `${host} · ${scopeLabel}`;
  const provLabels = (Array.isArray(s.providers) ? s.providers : []).map((p) => ({ github: 'GitHub', google: 'Google' }[p])).filter(Boolean);
  const q = s.quota || {};
  const limit = Number(q.limit) || 0, used = Number(q.used) || 0;
  const pct = limit > 0 ? Math.max(0, Math.min(100, Math.round((used / limit) * 100))) : 0;
  const pctLabel = used > 0 && pct === 0 ? '<1' : String(pct);
  // On the machine that runs Cometa there is no pairing and nothing to disconnect, so that variant has no button.
  const session = cloud
    ? [provLabels.length ? L('Entra con {list} usando el mismo correo verificado: siempre es la misma cuenta.', { list: new Intl.ListFormat(LOCALE, { type: 'disjunction' }).format(provLabels) }) : '', L('La sesión de este navegador caduca a los 30 días.')].filter(Boolean).join(' ')
    : local ? L('Este navegador está en el mismo equipo que Cometa: entra sin código y sin cuenta.')
      : L('Este navegador se emparejó con el código de 6 dígitos. La sesión caduca a los 30 días; puedes revocarla antes en Cometa: Ajustes › Panel web y nube.');
  const card = (o, id, title, meta, body) => `<section class="card" data-o="${o}" aria-labelledby="${id}"><div class="card-head"><h2 id="${id}">${title}</h2>${meta}</div>${body}</section>`;
  const identity = `<section class="card account-identity" data-o="1" aria-label="${attr(L('Identidad'))}">
    <div class="account-id-head"><span class="avatar-lg" aria-hidden="true">${cloud ? esc(initials(name, account)) : icon('host', 24)}</span><div><h2>${esc(name)}</h2><span class="email">${esc(account)}</span></div></div>
    <p class="quota-note">${esc(session)}</p>
    ${local ? '' : `<div class="account-actions"><button class="btn" id="account-logout" type="button">${cloud ? L('Cerrar sesión') : L('Desconectar')}</button></div>`}
  </section>`;
  const rules = cloud
    ? [L('Tus vuelos son privados: solo los ve tu cuenta.'), L('De las claves de sesión y de equipo solo se guarda una huella irreversible.'), L('La nube no puede pilotar el dron, grabar ni cambiar ajustes.'), L('Borrar un vuelo en tu equipo no borra su copia en la nube. Para vaciarla, elimina la cuenta.')]
    : [L('Lee tu carpeta de vuelos: no la copia ni la modifica.'), L('Sin cuenta y sin Internet: nada sale de {scope}.', { scope: local ? L('este equipo') : L('tu red o tailnet') }), L('No puede pilotar el dron, grabar ni cambiar ajustes.'), L('Se apaga desde Cometa: Ajustes › Panel web y nube.')];
  const privacy = card(5, 'acc-privacy', L('Privacidad y control'), '', `<ul class="account-rules">${rules.map((r) => `<li>${r}</li>`).join('')}</ul>`);
  let left = identity, right = privacy;
  if (cloud) {
    const split = storageSplit(used, limit), full = pct >= 90;
    const storage = card(2, 'acc-storage', L('Espacio en la nube'), '', `<div class="quota-lg ${full ? 'warn' : ''}"><div class="figures"><b>${fmtBytes(used)}</b><span>${L('de {used} · {pct} %', { used: fmtBytes(limit), pct: pctLabel })}</span></div>
        <div class="bar${split ? ' split' : ''}" role="meter" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${pct}" aria-label="${attr(L('Almacenamiento usado'))}">${split ? split.segs : `<i data-w="${pct || (used > 0 ? 1 : 0)}"></i>`}</div>${full ? `<p class="quota-alert" role="status">${L('Almacenamiento casi lleno.')}</p>` : ''}${split ? split.legend : ''}
        <p class="quota-note">${L('Cada archivo puede pesar hasta 90 MB.')}</p></div>`);
    const devicesCard = card(3, 'acc-devices', L('Equipos vinculados'), `<span class="meta">${devices ? devices.length : '—'}</span>`, `<div id="devices-body">${deviceListHtml(devices || [], devicesFailed)}</div>`);
    const steps = [[L('Equipo'), L('Cometa en tu ordenador')], [L('Tú eliges'), L('qué se sube')], [L('Nube privada'), L('solo tu cuenta')], [L('Panel'), L('solo lectura')]];
    const sync = card(4, 'acc-sync', L('Cómo se sincroniza'), '', `<ol class="account-sync">${steps.map(([t, d], i) => `<li><span aria-hidden="true">0${i + 1}</span><b>${t}</b><small>${d}</small></li>`).join('')}</ol>
        <p class="quota-note">${L('La app sube historial, rutas, gráficas y descargables; vídeos, fotos y avistamientos son opcionales. Nunca toca tu carpeta local.')}</p>`);
    left += devicesCard; right = storage + sync + privacy;
  }
  const danger = cloud
    ? `<details class="card danger-zone" id="danger-zone"><summary><span>${L('Zona de peligro')}</span><span class="meta">${L('Eliminar cuenta')}</span></summary><div class="dz-body"><p class="quota-note">${L('Eliminar la cuenta borra tu copia en la nube de inmediato y no se puede deshacer. La copia local y el panel local no se tocan.')}</p><div class="account-actions"><button class="btn danger" id="account-delete" type="button">${L('Eliminar cuenta')}</button></div></div></details>`
    : '';
  const view = $('#view');
  view.innerHTML = `<div class="row-head"><div><h1>${cloud ? L('Cuenta y nube') : L('Cuenta del panel')}</h1><p class="sub">${cloud ? L('Una identidad, una cuota y una sola regla: la nube nunca vuela.') : L('Panel local de solo lectura. Sin cuenta y sin Internet.')}</p></div>
    </div>
    <div class="account-grid"><div class="stack">${left}</div><div class="stack">${right}</div></div>${danger}`;
  applyBars(view);
  const lo = $('#account-logout'); if (lo) lo.onclick = logoutNow;
  const del = $('#account-delete'); if (del) del.onclick = deleteAccountNow;
  const retry = $('#devices-retry');
  if (retry) retry.onclick = async () => {
    retry.disabled = true; retry.setAttribute('aria-busy', 'true'); retry.textContent = L('Reintentando…');
    let list = null;
    try { const r = await api('/api/devices', { silent: true }); list = Array.isArray(r && r.devices) ? r.devices : []; state.devices = list; updateNetChip(); } catch (e) { if (e.message === 'unauthorized') return; }
    if (!list) { retry.disabled = false; retry.removeAttribute('aria-busy'); retry.textContent = L('Reintentar'); toast(L('Sigue sin responder. Inténtalo de nuevo en un momento.'), 'warn'); return; }
    const body = $('#devices-body'); if (body) { body.innerHTML = deviceListHtml(list, false); const n = $('#acc-devices'); if (n && n.nextElementSibling) n.nextElementSibling.textContent = list.length; }
  };
  const devicesBody = $('#devices-body');
  if (devicesBody) devicesBody.onclick = (ev) => {
    const btn = ev.target.closest && ev.target.closest('[data-unlink]');
    if (!btn) return;
    confirmDialog({
      title: L('Desvincular equipo'),
      message: btn.dataset.name + '\n' + L('Dejará de sincronizar hasta que lo vuelvas a vincular. Lo que ya subió se conserva.'),
      confirmLabel: L('Desvincular'),
      onConfirm: async () => {
        await api('/api/devices?id=' + encodeURIComponent(btn.dataset.unlink), { method: 'DELETE', headers: { 'X-Cometa-Delete': btn.dataset.unlink } });
        const r = await api('/api/devices', { silent: true });
        const list = Array.isArray(r && r.devices) ? r.devices : [];
        state.devices = list; updateNetChip();
        if (devicesBody.isConnected) { devicesBody.innerHTML = deviceListHtml(list, false); const n = $('#acc-devices'); if (n && n.nextElementSibling) n.nextElementSibling.textContent = list.length; }
      },
    });
  };
  sessionCard();
}

async function route(opts = {}) {
  closeOverview();
  if (!state.session || !state.session.authenticated) { if ($('#login').classList.contains('hidden')) showLogin(); return false; }
  showApp(); sessionCard();
  const hash = location.hash || '#/';
  releaseFlight(); stopLive(); closeModal(); closeFilterSheet();
  if (galleryIO) galleryIO.disconnect();
  if (document.activeElement !== $('#search')) openDrawer(false); // still typing: the box lives in the drawer
  if (hash.startsWith('#/reproductor') || hash.startsWith('#/graficas')) { const id = state.currentId ? '#/vuelo/' + encodeURIComponent(state.currentId) : '#/vuelo'; location.hash = id; return; }
  if (hash.startsWith('#/mapa')) { location.hash = '#/'; return; }
  if (hash.startsWith('#/vuelo')) return showView({ nav: 'flight', crumb: [L('Historial'), L('Vuelo')], title: L('Vuelo'), errorTitle: L('No se pudo cargar la misión'), back: true, loader: () => renderMission() }, opts);
  if (hash.startsWith('#/galeria')) return showView({ nav: 'gallery', crumb: [L('Galería')], title: L('Galería'), errorTitle: L('No se pudo cargar la galería ahora mismo.'), loader: () => renderGallery() }, opts);
  if (hash.startsWith('#/cuenta')) return showView({ nav: 'account', crumb: [L('Cuenta'), L('Nube y seguridad')], title: L('Cuenta'), loader: () => renderAccount() }, opts);
  return showView({
    nav: 'history', crumb: [L('Historial'), onOverview() ? L('Análisis') : L('Misiones')], title: onOverview() ? L('Análisis') : L('Historial'), errorTitle: L('No se pudo cargar el historial'),
    loader: async (live) => { if (await loadList() && live()) await renderHistoryView(); },
  }, opts);
}

function visibleOverlay() {
  for (const id of ['confirm-modal', 'shortcuts-modal', 'media-modal', 'filter-sheet']) {
    const el = document.getElementById(id);
    if (el && !el.classList.contains('hidden')) return el;
  }
  return null;
}
function trapFocus(ev, root) {
  const items = $$('a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])', root)
    .filter((el) => el.offsetParent !== null);
  if (!items.length) return;
  const first = items[0], last = items[items.length - 1];
  if (ev.shiftKey && document.activeElement === first) { ev.preventDefault(); last.focus(); }
  else if (!ev.shiftKey && document.activeElement === last) { ev.preventDefault(); first.focus(); }
}
function goFirstMission() {
  const m = state.missions.find((x) => x.has_gps) || state.missions[0];
  const id = state.currentId || (m && m.id);
  location.hash = id ? '#/vuelo/' + encodeURIComponent(id) : '#/vuelo';
}

function bindChrome() {
  const search = $('#search');
  const searchClear = $('#search-clear');
  const applySearch = async () => {
    if (!search) return;
    updateSearchClear();
    if (location.hash.startsWith('#/galeria')) { state.galleryFilter.q = search.value; await renderGallery(true); return; }
    state.filter.q = search.value;
    if (!onHistoryRoute()) { location.hash = '#/'; return; }
    await refreshHistory();
  };
  if (search) {
    search.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') { clearTimeout(search._timer); applySearch(); openDrawer(false); } });
    search.addEventListener('input', () => { clearTimeout(search._timer); search._timer = setTimeout(applySearch, 220); });
  }
  if (searchClear) searchClear.onclick = () => { if (!search) return; search.value = ''; clearTimeout(search._timer); applySearch(); search.focus(); };
  syncSearch();
  window.addEventListener('hashchange', syncSearch);
  const refreshBtn = $('#refresh-btn');
  if (refreshBtn) refreshBtn.onclick = async () => {
    refreshBtn.classList.add('spin'); refreshBtn.disabled = true;
    invalidateLibrary();
    try {
      if (state.cloud) await refreshSession();
      if (await route({ focus: false }) === false) throw new Error('refresh');
      toast(L('Datos actualizados'), 'ok');
    } catch (e) {
      if (state.session && e.message !== 'unauthorized') toast(L('No se pudo actualizar'), 'warn');
    } finally {
      refreshBtn.classList.remove('spin'); refreshBtn.disabled = false;
    }
  };
  // Back returns to where you were: each history entry remembers its scroll. New entries have no state and start at the top.
  history.scrollRestoration = 'manual';
  let scrollTimer;
  window.addEventListener('scroll', () => { clearTimeout(scrollTimer); scrollTimer = setTimeout(() => history.replaceState({ y: window.scrollY }, ''), 100); }, { passive: true });
  window.addEventListener('hashchange', () => { clearTimeout(scrollTimer); route().catch((e) => { if (e.message !== 'unauthorized') toast(L('Error al abrir la vista'), 'warn'); }); });
  const menu = $('#menu-btn'); if (menu) menu.onclick = () => openDrawer(!$('#side').classList.contains('open'));
  const bd = $('#drawer-backdrop'); if (bd) bd.onclick = () => openDrawer(false);
  $$('#side .nav-link').forEach((a) => a.addEventListener('click', () => openDrawer(false)));
  const fclose = $('#filter-close'); if (fclose) fclose.onclick = closeFilterSheet;
  const fbd = $('#filter-backdrop'); if (fbd) fbd.onclick = closeFilterSheet;
  const fapply = $('#filter-apply'); if (fapply) fapply.onclick = applyFilterSheet;
  const mbd = $('#media-backdrop'); if (mbd) mbd.onclick = closeModal;
  const cbd = $('#confirm-backdrop'); if (cbd) cbd.onclick = dismissConfirm;
  const sbd = $('#shortcuts-backdrop'); if (sbd) sbd.onclick = closeShortcuts;
  const sclose = $('#shortcuts-close'); if (sclose) sclose.onclick = closeShortcuts;
  const shortcutsBtn = $('#shortcuts-btn'); if (shortcutsBtn) shortcutsBtn.onclick = openShortcuts;
  window.addEventListener('online', () => { state.conn = 'ok'; updateNetChip(); toast(L('Conexión recuperada'), 'ok'); });
  window.addEventListener('offline', () => { state.conn = 'offline'; updateNetChip(); toast(L('Sin conexión. Los datos pueden no estar actualizados.'), 'warn'); });
  window.addEventListener('focus', refreshSessionSoon);
  document.addEventListener('visibilitychange', () => { refreshSessionSoon(); if (!document.hidden && $('#live-card')) refreshLiveCard(); });
  document.addEventListener('keydown', (ev) => {
    const target = ev.target;
    const typing = !!(target && (target.matches('input, textarea, select') || target.isContentEditable));
    const overlay = visibleOverlay();
    if (ev.key === 'Escape') {
      if (!$('#confirm-modal').classList.contains('hidden')) { dismissConfirm(); return; }
      if (!$('#shortcuts-modal').classList.contains('hidden')) { closeShortcuts(); return; }
      if (!$('#media-modal').classList.contains('hidden')) { closeModal(); return; }
      if (!$('#filter-sheet').classList.contains('hidden')) { closeFilterSheet(); return; }
      if ($('#side').classList.contains('open')) { openDrawer(false); return; }
      if (typing && target.id === 'search' && target.value) {
        target.value = ''; updateSearchClear();
        if (location.hash.startsWith('#/galeria')) { state.galleryFilter.q = ''; renderGallery(true); }
        else { state.filter.q = ''; if (onHistoryRoute()) refreshHistory(); }
        ev.preventDefault();
      }
      return;
    }
    if (ev.key === 'Enter' && overlay && overlay.id === 'confirm-modal') {
      const ok = $('#confirm-ok');
      if (ok && !ok.disabled && !(target && target.closest && target.closest('button, a'))) { ev.preventDefault(); ok.click(); }
      return;
    }
    if (ev.key === 'Tab' && overlay) { trapFocus(ev, overlay); return; }
    const searchChord = (ev.metaKey || ev.ctrlKey) && !ev.altKey && !ev.shiftKey && ev.key.toLowerCase() === 'k';
    const slash = !typing && !ev.metaKey && !ev.ctrlKey && !ev.altKey && ev.key === '/';
    if (search && !overlay && state.session?.authenticated && (searchChord || slash)) {
      ev.preventDefault();
      // A resize can update matches before the change event clears the drawer's inert flag.
      openDrawer(MQ_DRAWER.matches);
      search.focus(); search.select(); return;
    }
    if (typing || !state.session || !state.session.authenticated) return;
    if (ev.metaKey || ev.ctrlKey || ev.altKey) return;
    if (overlay) {
      if (overlay.id === 'media-modal' && (ev.key === 'ArrowLeft' || ev.key === 'ArrowRight') && !(target && target.closest && target.closest('video'))) {
        ev.preventDefault();
        const btn = $(ev.key === 'ArrowLeft' ? '#media-prev' : '#media-next');
        if (btn) btn.click();
      }
      return;
    }
    if (ev.key === '?') { ev.preventDefault(); openShortcuts(); return; }
    if (ev.key === 'g') { state.keyPrefix = 'g'; state.keyPrefixAt = Date.now(); return; }
    if (state.keyPrefix === 'g' && Date.now() - state.keyPrefixAt < 1200) {
      state.keyPrefix = '';
      const k = ev.key.toLowerCase();
      if (k === 'h') { location.hash = '#/'; return; }
      if (k === 'v' || k === 'f') { goFirstMission(); return; }
      if (k === 'a') { location.hash = '#/galeria'; return; }
      if (k === 'c') { location.hash = '#/cuenta'; return; }
    }
    if (ev.key === '1') { location.hash = '#/'; return; }
    if (ev.key === '2') { goFirstMission(); return; }
    if (ev.key === '3') { location.hash = '#/galeria'; return; }
    if (ev.key === '4') { location.hash = '#/cuenta'; return; }
    if (location.hash.startsWith('#/vuelo') && state.detail) {
      // Never hijack keys while focus is in a control that has its own use for them (video, fields, buttons, sliders).
      if (!(target && target.closest && target.closest(FLIGHT_OWN_KEYS))) seekKey(ev, false);
    }
  });
}

function setLoginError(message, bad = false) {
  const err = $(state.cloud ? '#cloud-error' : '#login-error'); if (err) err.textContent = message || '';
  const input = $('#pair-code');
  if (input && !state.cloud) { input.classList.toggle('invalid', !!bad); if (bad) input.setAttribute('aria-invalid', 'true'); else input.removeAttribute('aria-invalid'); }
}
// A wrong code, a rate limit and an unreachable panel are different failures: say which one it is.
function pairError(e) {
  if (e.kind === 'offline') return L('No se pudo conectar con el panel. Comprueba la red y que Cometa siga abierto en el equipo.');
  if (e.status === 429 || (e.data && e.data.error === 'rate_limited')) return L('Demasiados intentos. Espera un minuto.');
  if (e.kind === 'server') return L('El panel no pudo responder (HTTP {status}). Inténtalo de nuevo en un momento.', { status: e.status });
  return L('Código incorrecto o caducado.');
}
function bindLogin() {
  const form = $('#login-form');
  if (!form) return;
  form.addEventListener('submit', async (ev) => {
    ev.preventDefault();
    setLoginError('');
    const raw = $('#pair-code').value.replace(/\s+/g, '');
    if (!/^[0-9]{6}$/.test(raw)) { setLoginError(L('Escribe los 6 dígitos del código.'), true); return; }
    const submit = form.querySelector('button[type="submit"]');
    if (submit) submit.disabled = true;
    try {
      await api('/api/pair', { method: 'POST', body: { code: raw } });
      state.session = await api('/api/session');
      if (!state.session.authenticated) { state.session = null; setLoginError(L('El código no es válido.'), true); return; }
      showApp(); bindChromeOnce(); await route({ focus: false });
    } catch (e) {
      setLoginError(pairError(e), e.kind !== 'offline' && e.kind !== 'server');
    } finally {
      if (submit) submit.disabled = false;
    }
  });
  const input = $('#pair-code');
  if (input) {
    input.addEventListener('input', () => {
      setLoginError('');
      const digits = input.value.replace(/\D/g, '').slice(0, 6);
      input.value = digits.length > 3 ? `${digits.slice(0, 3)} ${digits.slice(3)}` : digits;
    });
  }
}
// While any modal or sheet is open the page behind does not scroll and #app is inert; focus returns to the opener on close.
function watchOverlays() {
  let wasOpen = false;
  const sync = () => {
    const overlay = visibleOverlay();
    const open = !!overlay;
    for (const id of ['media-modal', 'filter-sheet', 'shortcuts-modal']) {
      const dialog = document.getElementById(id);
      if (dialog) dialog.inert = open && overlay !== dialog;
    }
    document.body.classList.toggle('modal-open', open);
    const app = $('#app'); if (app) app.inert = open;
    if (wasOpen && !open) {
      const o = state.lastOpener;
      if (state.session && o && !o.isConnected && document.activeElement === document.body) focusView();
      if (o && o.isConnected && (!document.activeElement || document.activeElement === document.body || document.activeElement.closest('.hidden'))) { try { o.focus({ preventScroll: true }); } catch (e) { /* ignore */ } }
    }
    wasOpen = open;
  };
  const mo = new MutationObserver(sync);
  ['confirm-modal', 'shortcuts-modal', 'media-modal', 'filter-sheet'].forEach((id) => { const el = document.getElementById(id); if (el) mo.observe(el, { attributes: true, attributeFilter: ['class'] }); });
  document.addEventListener('focusin', (ev) => {
    const t = ev.target;
    if (t && t.closest && !t.closest('.modal-wrap, .sheet-wrap') && !document.body.classList.contains('modal-open')) state.lastOpener = t;
  });
}
let chromeBound = false;
function bindChromeOnce() {
  if (chromeBound) return;
  chromeBound = true;
  bindChrome();
  watchOverlays();
  const view = $('#view');
  if (view) {
    const idOf = (ev) => { const el = ev.target.closest && ev.target.closest('[data-mission]'); return el ? el.dataset.mission : null; };
    view.addEventListener('mouseover', (ev) => highlightMission(idOf(ev)));
    view.addEventListener('mouseleave', () => highlightMission(null));
    view.addEventListener('focusin', (ev) => highlightMission(idOf(ev)));
    view.addEventListener('focusout', () => highlightMission(null));
  }
  clearInterval(state.sessionTimer);
  state.sessionTimer = setInterval(() => { if (state.cloud && state.session && state.session.authenticated && !document.hidden) refreshSession(); }, 60000);
  if (state.cloud) refreshDevices();
}

let booted = false;
async function boot() {
  if (!booted) { booted = true; if (window.applyI18n) window.applyI18n(); $('.skip-link').onclick = (ev) => { ev.preventDefault(); focusView(); }; bindLogin(); }
  let session;
  try { session = await api('/api/session'); } catch (e) {
    if (e.kind === 'unauthorized') showLogin(); else showPanelDown(e);
    return;
  }
  state.cloud = !!(session.cloud || session.scope === 'cloud');
  state.providers = Array.isArray(session.providers) ? session.providers : [];
  state.session = session;
  if (!session.authenticated) { showLogin(session); return; }
  showApp(); bindChromeOnce();
  try { await route({ focus: false }); } catch (e) { if (e.message !== 'unauthorized') toast(L('Error al abrir la vista'), 'warn'); }
}
document.addEventListener('DOMContentLoaded', boot);
