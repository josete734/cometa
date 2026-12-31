// "Copy link" for phones: clipboard when allowed, otherwise show the URL selected (or jump to the download block when the box has no field).
function wireCopyLink(button) {
  const box = button.closest("[data-copy]");
  const status = box.querySelector(".dl-status");
  const field = box.querySelector(".dl-url");
  const label = button.querySelector("strong");
  const idle = label.textContent;
  const url = location.href.split("#")[0] + "#download";
  let timer = 0;
  button.addEventListener("click", async () => {
    clearTimeout(timer);
    let message = button.dataset.done;
    try {
      await navigator.clipboard.writeText(url);
      if (field) field.hidden = true;
    } catch {
      message = button.dataset.manual;
      if (field) {
        field.hidden = false;
        field.value = url;
        field.focus();
        field.select();
      } else {
        location.hash = "#download";
      }
    }
    label.textContent = status.textContent = message;
    timer = setTimeout(() => { label.textContent = idle; status.textContent = ""; }, 2600);
  });
}

let sampleRequest;
(() => {
  // The language redirect runs in the inline <head> script (before first paint); here the switch stores the visitor's choice.
  const LANG_KEY = "cometa.lang";
  document.querySelectorAll("a[hreflang]").forEach((link) => {
    link.addEventListener("click", () => {
      try { localStorage.setItem(LANG_KEY, link.getAttribute("hreflang")); } catch {}
    });
  });

  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  document.querySelectorAll('[data-dl="copy"]').forEach(wireCopyLink);
  // CSS already shows the Mac button first on a Mac; the DOM follows so that Tab keeps the same order.
  if (document.documentElement.dataset.os === "mac") {
    document.querySelectorAll('.dl-row [data-dl="mac"]').forEach((link) => link.parentNode.prepend(link));
  }

  // Mobile menu: close on navigation, outside click, or Escape.
  const menu = document.querySelector("details.menu");
  if (menu) {
    const summary = menu.querySelector("summary");
    summary?.setAttribute("aria-expanded", "false");
    menu.addEventListener("toggle", () => summary?.setAttribute("aria-expanded", menu.open ? "true" : "false"));
    menu.querySelectorAll("a").forEach((link) => {
      link.addEventListener("click", () => {
        menu.open = false;
      });
    });
    document.addEventListener("click", (event) => {
      if (menu.open && !menu.contains(event.target)) menu.open = false;
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && menu.open) {
        menu.open = false;
        summary?.focus();
      }
    });
  }

  // Hero view tabs (the header label and chip follow the selected view).
  const tabs = Array.from(document.querySelectorAll('.view-tabs [role="tab"]'));
  const shotLabel = document.getElementById("shot-label");
  const shotChip = document.getElementById("shot-chip");
  const selectTab = (tab, moveFocus) => {
    tabs.forEach((item) => {
      const selected = item === tab;
      item.setAttribute("aria-selected", selected ? "true" : "false");
      item.tabIndex = selected ? 0 : -1;
      const panel = document.getElementById(item.getAttribute("aria-controls"));
      if (panel) panel.hidden = !selected;
    });
    if (shotLabel && tab.dataset.label) shotLabel.textContent = tab.dataset.label;
    if (shotChip && tab.dataset.chip) shotChip.textContent = tab.dataset.chip;
    if (moveFocus) tab.focus();
  };
  tabs.forEach((tab, index) => {
    tab.addEventListener("click", () => selectTab(tab, false));
    tab.addEventListener("keydown", (event) => {
      let next = null;
      if (event.key === "ArrowRight") next = (index + 1) % tabs.length;
      else if (event.key === "ArrowLeft") next = (index - 1 + tabs.length) % tabs.length;
      else if (event.key === "Home") next = 0;
      else if (event.key === "End") next = tabs.length - 1;
      if (next !== null) {
        event.preventDefault();
        selectTab(tabs[next], true);
      }
    });
  });

  initTabWarmup();
  initHeroVideo(reduceMotion);
  initSticky();
  initZoom();
  initThread(reduceMotion);
  initScrollSpy();

  // Scroll reveal: one gentle entrance per block. Nothing is hidden until this script runs, and never with reduced motion.
  if (!reduceMotion && "IntersectionObserver" in window) {
    const io = new IntersectionObserver((entries) => {
      entries.forEach((entry) => {
        if (!entry.isIntersecting) return;
        entry.target.classList.add("in");
        io.unobserve(entry.target);
      });
    }, { rootMargin: "0px 0px -8% 0px", threshold: 0.08 });
    document.documentElement.classList.add("reveal");
    document.querySelectorAll("[data-reveal]").forEach((el) => io.observe(el));
  }

  const replay = document.getElementById("replay");
  if (replay) {
    initReview(replay);
    lazyReplay(replay, reduceMotion);
  }
})();

// The other hero tabs are fetched on the first hover, touch or focus of the tab list, so switching is instant.
function initTabWarmup() {
  const list = document.querySelector(".view-tabs");
  if (!list) return;
  let warmed = false;
  const warm = () => {
    if (warmed) return;
    warmed = true;
    document.querySelectorAll(".hero-stage img").forEach((img) => {
      const copy = new Image();
      copy.decoding = "async";
      copy.src = img.currentSrc || img.src;
    });
  };
  ["pointerenter", "focusin", "touchstart"].forEach((type) => list.addEventListener(type, warm, { once: true, passive: true }));
}

// Mobile action bar: shown once the hero buttons have scrolled away, hidden while another main button is on screen.
function initSticky() {
  const bar = document.getElementById("stick");
  const actions = Array.from(document.querySelectorAll(".hero .dl, .cloud-copy .btn, #download .dl"));
  if (!bar || !actions.length || !("IntersectionObserver" in window)) return;
  const onScreen = new Set();
  bar.hidden = false;
  const io = new IntersectionObserver((entries) => {
    entries.forEach((entry) => { onScreen[entry.isIntersecting ? "add" : "delete"](entry.target); });
    const on = !onScreen.size && actions[0].getBoundingClientRect().bottom < 0;
    bar.classList.toggle("on", on);
    document.documentElement.classList.toggle("has-stick", on);
  });
  actions.forEach((el) => io.observe(el));
}

// Hero demo video: starts when the hero is visible and the page has loaded (never on narrow screens, slow connections, with reduced motion or data saver);
// the button always works. Pauses when scrolled away or when another tab is chosen.
function initHeroVideo(reduceMotion) {
  const video = document.getElementById("hero-video");
  const button = document.getElementById("hero-video-btn");
  if (!video || !button) return;
  video.controls = false;
  video.muted = true;
  button.hidden = false;
  const manual = reduceMotion || navigator.connection?.saveData === true || /[23]g/.test(navigator.connection?.effectiveType) || !window.matchMedia("(min-width: 901px)").matches;
  let userPaused = false;
  let visible = false;
  let loaded = document.readyState === "complete";
  const sync = () => button.setAttribute("aria-pressed", video.paused ? "false" : "true");
  const auto = () => {
    if (manual || userPaused || !visible || !loaded || !video.paused) return;
    video.play().catch(() => {});
  };
  video.addEventListener("play", sync);
  video.addEventListener("pause", sync);
  button.addEventListener("click", () => {
    if (video.paused) {
      userPaused = false;
      video.play().catch(() => {});
    } else {
      userPaused = true;
      video.pause();
    }
  });
  if ("IntersectionObserver" in window) {
    new IntersectionObserver((entries) => {
      visible = entries[entries.length - 1].isIntersecting;
      if (visible) auto();
      else if (!video.paused) video.pause();
    }, { threshold: 0.35 }).observe(video);
  }
  if (!loaded) window.addEventListener("load", () => { loaded = true; auto(); }, { once: true });
  sync();
}

// Click-to-zoom for screenshots with a native <dialog> (Esc and backdrop close; focus returns to the trigger).
function initZoom() {
  const dialog = document.getElementById("zoom");
  if (!dialog || typeof dialog.showModal !== "function") return;
  const image = document.getElementById("zoom-img");
  const caption = document.getElementById("zoom-cap");
  let trigger = null;
  document.querySelectorAll(".zoom-btn").forEach((button) => {
    button.addEventListener("click", () => {
      const source = button.querySelector("img");
      trigger = button;
      image.src = source.currentSrc || source.src;
      image.alt = source.alt;
      caption.textContent = source.alt;
      dialog.showModal();
      const body = image.parentNode;
      body.scrollLeft = (body.scrollWidth - body.clientWidth) / 2; // phones pan a larger image: start in the middle
    });
  });
  dialog.addEventListener("click", (event) => { if (event.target === dialog) dialog.close(); });
  document.getElementById("zoom-close").addEventListener("click", () => dialog.close());
  dialog.addEventListener("close", () => { if (trigger) trigger.focus(); });
}

// One orange route through the story rows: it is measured from the row nodes, drawn once as each row scrolls in.
function initThread(reduceMotion) {
  const rows = document.getElementById("story-rows");
  const svg = document.getElementById("story-thread");
  if (!rows || !svg) return;
  const NS = "http://www.w3.org/2000/svg";
  const items = Array.from(rows.querySelectorAll(".story-row"));
  const drawn = [];
  const center = (row) => {
    const node = row.querySelector(".story-node");
    return { x: row.offsetLeft + node.offsetLeft + node.offsetWidth / 2, y: row.offsetTop + node.offsetTop + node.offsetHeight / 2 };
  };
  const build = () => {
    const width = rows.offsetWidth;
    const height = rows.offsetHeight;
    svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
    svg.textContent = "";
    const points = items.map(center);
    const legs = [`M${points[0].x} 0L${points[0].x} ${points[0].y}`];
    for (let i = 0; i < points.length - 1; i += 1) {
      const a = points[i];
      const b = points[i + 1];
      const exit = items[i].offsetTop + items[i].offsetHeight + 14;
      const entry = items[i + 1].offsetTop - 14;
      const mid = (exit + entry) / 2;
      legs.push(entry > exit
        ? `M${a.x} ${a.y}L${a.x} ${exit}C${a.x} ${mid} ${b.x} ${mid} ${b.x} ${entry}L${b.x} ${b.y}`
        : `M${a.x} ${a.y}L${b.x} ${b.y}`);
    }
    const last = points[points.length - 1];
    legs.push(`M${last.x} ${last.y}L${last.x} ${height}`);
    const base = document.createElementNS(NS, "path");
    base.setAttribute("class", "thread-base");
    base.setAttribute("d", legs.join(""));
    svg.appendChild(base);
    legs.forEach((d, index) => {
      const seg = document.createElementNS(NS, "path");
      seg.setAttribute("class", "thread-seg");
      seg.setAttribute("pathLength", "1");
      seg.setAttribute("d", d);
      if (drawn[index]) {
        seg.style.transition = "none";
        seg.classList.add("drawn");
      }
      svg.appendChild(seg);
    });
  };
  const draw = (index, delay) => {
    if (drawn[index]) return;
    drawn[index] = true;
    const seg = svg.querySelectorAll(".thread-seg")[index];
    if (!seg) return;
    seg.style.transitionDelay = `${delay || 0}ms`;
    seg.classList.add("drawn");
  };
  build();
  if (reduceMotion || !("IntersectionObserver" in window)) {
    for (let i = 0; i <= items.length; i += 1) drawn[i] = true;
    build();
  } else {
    const io = new IntersectionObserver((entries) => {
      entries.forEach((entry) => {
        if (!entry.isIntersecting) return;
        const index = items.indexOf(entry.target);
        draw(index, 0);
        if (index === items.length - 1) draw(items.length, 900);
        io.unobserve(entry.target);
      });
    }, { threshold: 0.3 });
    items.forEach((row) => io.observe(row));
  }
  if ("ResizeObserver" in window) {
    let frame = 0;
    new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(build);
    }).observe(rows);
  }
}

// Marks the nav link of the section in view.
function initScrollSpy() {
  const links = Array.from(document.querySelectorAll('.nav-main a[href^="#"]'));
  if (!links.length || !("IntersectionObserver" in window)) return;
  const set = (id) => links.forEach((link) => {
    if (link.getAttribute("href") === `#${id}`) link.setAttribute("aria-current", "true");
    else link.removeAttribute("aria-current");
  });
  const io = new IntersectionObserver((entries) => {
    entries.forEach((entry) => { if (entry.isIntersecting) set(entry.target.id); });
  }, { rootMargin: "-45% 0px -50% 0px" });
  document.querySelectorAll("main > section[id]").forEach((section) => io.observe(section));
}

function parseFlightCsv(text) {
  const lines = text.trim().split(/\r?\n/);
  const header = lines.shift().split(",");
  return lines
    .filter((line) => line.trim() !== "")
    .map((line) => {
      const cells = line.split(",");
      const row = {};
      header.forEach((key, index) => {
        row[key] = Number(cells[index]);
      });
      return {
        ts: row.ts,
        lat: row.lat,
        lon: row.lon,
        alt: row.alt_m,
        batt: row.batt_soc,
        speed: row.speed_ms,
        link: row.link_age_ms,
      };
    });
}

function formatClock(seconds) {
  const whole = Math.max(0, Math.floor(seconds + 1e-6));
  return `${String(Math.floor(whole / 60)).padStart(2, "0")}:${String(whole % 60).padStart(2, "0")}`;
}

// The replay (CSV fetch included) only starts when the section nears the viewport.
function lazyReplay(section, reduceMotion) {
  if (!("IntersectionObserver" in window)) {
    initReplay(section, reduceMotion);
    return;
  }
  const io = new IntersectionObserver((entries) => {
    if (!entries.some((entry) => entry.isIntersecting)) return;
    io.disconnect();
    initReplay(section, reduceMotion);
  }, { rootMargin: "600px 0px" });
  io.observe(section);
}

async function initReplay(section, reduceMotion) {
  const isEs = section.dataset.lang === "es";
  const T = isEs
    ? { take: "Despegue", land: "Aterrizaje", of: "de", playing: "Reproduciendo la repetición", paused: "Repetición en pausa", ended: "Repetición terminada" }
    : { take: "Take-off", land: "Landing", of: "of", playing: "Replay playing", paused: "Replay paused", ended: "Replay finished" };
  const consoleEl = section.querySelector(".console");
  let rows;
  try {
    rows = parseFlightCsv(await sampleCsv(section));
  } catch {
    section.querySelector(".console-grid").hidden = true;
    const message = document.createElement("p");
    message.className = "console-msg mono";
    message.setAttribute("role", "alert");
    message.textContent = isEs ? "No se han podido cargar los datos del vuelo de ejemplo." : "The sample flight data could not be loaded.";
    consoleEl.append(message);
    return;
  }
  if (!rows || rows.length < 2) return;

  const duration = rows[rows.length - 1].ts - rows[0].ts || rows.length - 1;
  const times = rows.map((row) => row.ts - rows[0].ts);
  const $ = (selector) => section.querySelector(selector);
  const NS = "http://www.w3.org/2000/svg";

  const range = $("#replay-range");
  const playBtn = $("#replay-play");
  const clock = $("#map-clock");
  const timeLabel = $("#replay-time");
  const coords = $("#map-coords");
  const status = $("#replay-status");
  const out = {
    alt: $("#val-alt"),
    speed: $("#val-speed"),
    batt: $("#val-batt"),
    link: $("#val-link"),
    chartAlt: $("#chart-alt"),
    chartBatt: $("#chart-batt"),
    chartLink: $("#chart-link"),
  };

  // Project the real lat/lon samples into the SVG map viewBox.
  const width = 600;
  const height = 430;
  const pad = { left: 48, right: 48, top: 58, bottom: 44 };
  const lat0 = rows.reduce((sum, row) => sum + row.lat, 0) / rows.length;
  const metersPerLon = Math.cos((lat0 * Math.PI) / 180) * 111320;
  const rawPoints = rows.map((row) => ({ x: row.lon * metersPerLon, y: -row.lat * 110540 }));
  const minX = Math.min(...rawPoints.map((p) => p.x));
  const maxX = Math.max(...rawPoints.map((p) => p.x));
  const minY = Math.min(...rawPoints.map((p) => p.y));
  const maxY = Math.max(...rawPoints.map((p) => p.y));
  const spanX = maxX - minX || 1;
  const spanY = maxY - minY || 1;
  const scale = Math.min((width - pad.left - pad.right) / spanX, (height - pad.top - pad.bottom) / spanY);
  const offsetX = pad.left + (width - pad.left - pad.right - spanX * scale) / 2;
  const offsetY = pad.top + (height - pad.top - pad.bottom - spanY * scale) / 2;
  const points = rawPoints.map((p) => ({
    x: offsetX + (p.x - minX) * scale,
    y: offsetY + (p.y - minY) * scale,
  }));
  const routePath = `M${points.map((p) => `${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join("L")}`;

  const basePath = $("#route-base");
  const donePath = $("#route-done");
  const marker = $("#route-marker");
  const startDot = $("#route-start");
  const endDot = $("#route-end");
  basePath.setAttribute("d", routePath);
  donePath.setAttribute("d", routePath);
  const totalLength = donePath.getTotalLength();
  // Distance flown up to each sample: speed is not constant, so time alone would let the line run ahead of the marker.
  const flown = [0];
  for (let i = 1; i < points.length; i += 1) flown.push(flown[i - 1] + Math.hypot(points[i].x - points[i - 1].x, points[i].y - points[i - 1].y));
  donePath.style.strokeDasharray = `${totalLength}`;
  donePath.style.strokeDashoffset = "0";
  const first = points[0];
  const lastPoint = points[points.length - 1];
  startDot.setAttribute("cx", first.x.toFixed(1));
  startDot.setAttribute("cy", first.y.toFixed(1));
  endDot.setAttribute("cx", lastPoint.x.toFixed(1));
  endDot.setAttribute("cy", lastPoint.y.toFixed(1));

  // Take-off and landing labels on the map. SVG text is scaled back so it stays about 11.5 px on screen.
  const svg = $("#replay-map");
  const labelGroup = startDot.parentNode;
  const makeLabel = (text) => {
    const el = document.createElementNS(NS, "text");
    el.setAttribute("class", "route-label");
    el.textContent = text;
    labelGroup.appendChild(el);
    return el;
  };
  const startLabel = makeLabel(T.take);
  const endLabel = makeLabel(T.land);
  const placeLabels = () => {
    const box = svg.getBoundingClientRect();
    const k = Math.min(box.width / width, box.height / height) || 1;
    const size = 11.5 / k;
    const gap = 10 / k;
    const apart = lastPoint.x - first.x;
    // Opposite sides, so two nearby points never overlap: the one further left reads to the left.
    const startLeft = apart >= 0;
    [[startLabel, first, startLeft], [endLabel, lastPoint, !startLeft]].forEach(([el, p, left]) => {
      el.setAttribute("font-size", size.toFixed(2));
      el.setAttribute("stroke-width", (3 / k).toFixed(2));
      el.setAttribute("y", (p.y + size * 0.34).toFixed(1));
      const wide = el.getComputedTextLength();
      let toLeft = left;
      if (toLeft && p.x - gap - wide < 2) toLeft = false;
      else if (!toLeft && p.x + gap + wide > width - 2) toLeft = true;
      el.setAttribute("text-anchor", toLeft ? "end" : "start");
      el.setAttribute("x", (toLeft ? p.x - gap : p.x + gap).toFixed(1));
    });
  };
  placeLabels();
  if ("ResizeObserver" in window) new ResizeObserver(placeLabels).observe(svg);

  // Build the three charts from the same samples.
  const chartViews = [
    { key: "alt", min: 0, max: 34, format: (v) => `${v.toFixed(1)} m` },
    { key: "batt", min: 60, max: 100, format: (v) => `${Math.round(v)} %` },
    { key: "link", min: 0, max: 80, format: (v) => `${Math.round(v)} ms` },
  ];
  const chartLeft = 2;
  const chartRight = 398;
  const chartTop = 5;
  const chartBottom = 52;
  const chartX = (t) => chartLeft + (Math.min(1, Math.max(0, t / duration)) * (chartRight - chartLeft));
  const charts = chartViews.map((cfg) => {
    const figure = section.querySelector(`.rchart[data-chart="${cfg.key}"]`);
    const y = (value) => chartBottom - ((value - cfg.min) / (cfg.max - cfg.min)) * (chartBottom - chartTop);
    const line = rows
      .map((row, i) => `${i === 0 ? "M" : "L"}${chartX(times[i]).toFixed(1)} ${y(row[cfg.key]).toFixed(1)}`)
      .join("");
    const area = `${line}L${chartX(duration).toFixed(1)} 56L${chartX(0).toFixed(1)} 56Z`;
    figure.querySelector(".chart-line").setAttribute("d", line);
    figure.querySelector(".chart-area").setAttribute("d", area);
    return {
      figure,
      cfg,
      cursor: figure.querySelector(".chart-cursor"),
      valueEl: section.querySelector(`#chart-${cfg.key}`),
      seekFromPointer: null,
    };
  });

  const sampleAt = (time) => {
    const last = rows.length - 1;
    if (time <= 0) return { ...rows[0], f: 0 };
    if (time >= duration) return { ...rows[last], f: last };
    let lo = 0;
    let hi = last;
    while (hi - lo > 1) {
      const mid = (lo + hi) >> 1;
      if (times[mid] <= time) lo = mid;
      else hi = mid;
    }
    const gap = times[hi] - times[lo] || 1;
    const f = (time - times[lo]) / gap;
    const a = rows[lo];
    const b = rows[hi];
    const mix = (p, q) => p + (q - p) * f;
    return {
      lat: mix(a.lat, b.lat),
      lon: mix(a.lon, b.lon),
      alt: mix(a.alt, b.alt),
      batt: mix(a.batt, b.batt),
      speed: mix(a.speed, b.speed),
      link: mix(a.link, b.link),
      f: lo + f,
    };
  };

  // The shortcuts are in the HTML; here they get their mark on the scrubber.
  const ticksEl = $("#replay-ticks");
  const chips = Array.from(section.querySelectorAll(".ev-chip"), (chip) => {
    const at = Number(chip.dataset.at);
    const tick = document.createElement("span");
    tick.className = "scrub-tick";
    tick.style.left = `calc(8px + (100% - 16px) * ${(at / duration).toFixed(4)})`;
    ticksEl.appendChild(tick);
    return { chip, at };
  });

  const render = (time) => {
    const t = Math.min(duration, Math.max(0, time));
    const s = sampleAt(t);

    out.alt.textContent = s.alt.toFixed(1);
    out.speed.textContent = s.speed.toFixed(1);
    out.batt.textContent = String(Math.round(s.batt));
    out.link.textContent = String(Math.round(s.link));

    const clockText = formatClock(t);
    clock.textContent = clockText;
    timeLabel.textContent = `${clockText} / ${formatClock(duration)}`;
    const west = isEs ? "O" : "W";
    coords.textContent = `${Math.abs(s.lat).toFixed(5)}° N · ${Math.abs(s.lon).toFixed(5)}° ${west}`;

    // Marker position between the two surrounding samples.
    const last = points.length - 1;
    const i0 = Math.min(last, Math.floor(s.f));
    const i1 = Math.min(last, i0 + 1);
    const frac = s.f - i0;
    const px = points[i0].x + (points[i1].x - points[i0].x) * frac;
    const py = points[i0].y + (points[i1].y - points[i0].y) * frac;
    marker.setAttribute("transform", `translate(${px.toFixed(1)} ${py.toFixed(1)})`);
    donePath.style.strokeDashoffset = String(totalLength * (1 - (flown[i0] + (flown[i1] - flown[i0]) * frac) / (flown[last] || 1)));

    charts.forEach(({ cursor, valueEl, cfg }) => {
      const cx = chartX(t);
      cursor.setAttribute("x1", cx.toFixed(1));
      cursor.setAttribute("x2", cx.toFixed(1));
      valueEl.textContent = cfg.format(s[cfg.key]);
    });

    let near = 0;
    chips.forEach((item, index) => { if (Math.abs(item.at - t) < Math.abs(chips[near].at - t)) near = index; });
    chips.forEach((item, index) => {
      if (index === near && Math.abs(item.at - t) < 1) item.chip.setAttribute("aria-current", "true");
      else item.chip.removeAttribute("aria-current");
    });

    range.value = String(Math.round(t));
    range.style.setProperty("--progress", `${((t / duration) * 100).toFixed(2)}%`);
    range.setAttribute("aria-valuetext", `${clockText} ${T.of} ${formatClock(duration)}`);
  };

  let current = Math.min(194, duration);
  let playing = false;
  let rafId = 0;
  let lastFrame = 0;
  let interacted = false;
  let playbackRate = 15;

  // Only play, pause and the end are announced (a polite status line); the button keeps one stable label plus aria-pressed.
  const announce = (message) => {
    if (!status) return;
    status.textContent = "";
    setTimeout(() => { status.textContent = message; }, 60);
  };
  const stop = (message) => {
    const was = playing;
    playing = false;
    cancelAnimationFrame(rafId);
    playBtn.setAttribute("aria-pressed", "false");
    if (was && message) announce(message);
  };
  const tick = (now) => {
    if (!playing) return;
    const dt = Math.min((now - lastFrame) / 1000, 0.1);
    lastFrame = now;
    current = Math.min(duration, current + dt * playbackRate);
    render(current);
    if (current >= duration) {
      stop(interacted && T.ended); // the autoplay ends in silence
      return;
    }
    rafId = requestAnimationFrame(tick);
  };
  const play = (message) => {
    if (current >= duration - 0.05) current = 0;
    playing = true;
    playBtn.setAttribute("aria-pressed", "true");
    if (message) announce(message);
    lastFrame = performance.now();
    rafId = requestAnimationFrame(tick);
  };
  // Any real interaction ends the autoplay for good.
  const touched = () => { interacted = true; };

  playBtn.addEventListener("click", () => {
    touched();
    if (playing) stop(T.paused);
    else play(T.playing);
  });

  range.max = String(duration);
  range.addEventListener("input", () => {
    touched();
    stop(T.paused);
    current = Number(range.value);
    render(current);
  });

  chips.forEach(({ chip, at }) => {
    chip.addEventListener("click", () => {
      touched();
      stop(T.paused);
      current = at;
      render(current);
    });
  });

  charts.forEach((chart) => {
    const seek = (event) => {
      const rect = chart.figure.getBoundingClientRect();
      const ratio = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
      current = ratio * duration;
      render(current);
    };
    chart.figure.addEventListener("pointerdown", (event) => {
      event.preventDefault();
      touched();
      stop(T.paused);
      chart.figure.setPointerCapture?.(event.pointerId);
      seek(event);
    });
    chart.figure.addEventListener("pointermove", (event) => {
      if (event.buttons === 1) {
        stop();
        seek(event);
      }
    });
  });

  const rateButton = $("#replay-rate");
  const rateLabel = rateButton.getAttribute("aria-label");
  rateButton.setAttribute("aria-label", rateLabel + " " + rateButton.textContent);
  rateButton.onclick = () => {
    touched();
    playbackRate = ({15:1, 1:2, 2:4, 4:8, 8:15})[playbackRate];
    rateButton.textContent = playbackRate + "×";
    rateButton.setAttribute("aria-label", rateLabel + " " + rateButton.textContent);
  };
  section.addEventListener("review-open", () => { touched(); stop(); });
  section.addEventListener("review-back", event => {
    if (Number.isFinite(event.detail)) {
      touched(); stop(); current = event.detail; render(current);
    }
  });
  render(current);

  // It stops when it leaves the screen. The first time it is mostly on screen it plays once from 00:00 (never with reduced motion, never after the visitor touched it).
  if ("IntersectionObserver" in window) {
    let autoplay = !reduceMotion;
    new IntersectionObserver((entries) => {
      const entry = entries[entries.length - 1];
      const shown = entry.intersectionRect.height;
      if (!entry.isIntersecting) stop();
      if (!autoplay || !entry.isIntersecting || shown < Math.min(entry.boundingClientRect.height * 0.6, window.innerHeight * 0.7)) return;
      autoplay = false;
      if (interacted || playing || consoleEl.hidden) return;
      current = 0;
      render(0);
      play();
    }, { threshold: [0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1] }).observe(consoleEl);
  }
}

// Both views share one request for the public example. Imports stay in memory.
function sampleCsv(section) {
  return sampleRequest ??= fetch(section.dataset.csv).then(response => {
    if (!response.ok) throw Error("sample");
    return response.text();
  }).catch(error => { sampleRequest = null; throw error; });
}

function initReview(section) {
  const es = section.dataset.lang === "es";
  const t = (a,b) => es ? a : b;
  const get = id => section.querySelector("#review-" + id);
  const input = get("file"), message = get("message"), view = get("view");
  const classic = section.querySelector(".console"), panel = get("advanced-panel");
  let generation = 0, review, local = false, time = 0;
  function show(advanced) {
    classic.hidden = advanced;
    panel.hidden = !advanced;
    get("sample").setAttribute("aria-pressed", String(!advanced));
    get("advanced").setAttribute("aria-pressed", String(advanced));
  }
  function close() {
    generation++;
    const wasOpen = !!review;
    review?.destroy();
    review = null;
    message.textContent = "";
    get("name").textContent = "";
    get("sample").textContent = t("Repetición", "Replay");
    show(false);
    if (wasOpen) section.dispatchEvent(new CustomEvent("review-back", {detail:local ? null : time}));
    local = false;
  }
  async function load(file) {
    if (!file && review && !local) return;
    const id = ++generation;
    message.textContent = t("Leyendo vuelo…","Reading flight…");
    try {
      if (file && file.size > CometaReview.maxBytes) throw Error("size");
      const data = CometaReview.readCsv(file ? await file.text() : await sampleCsv(section));
      if (id !== generation) return;
      const start = file ? 0 : Number(section.querySelector("#replay-range").value);
      section.dispatchEvent(new Event("review-open"));
      review?.destroy();
      show(true);
      review = CometaReview.mount(view,data.rows,{spanish:es, start, onTime:seconds => { time = seconds; }});
      local = !!file;
      get("clear").hidden = !local;
      get("sample").textContent = local ? t("Volver al ejemplo","Back to sample") : t("Repetición","Replay");
      get("name").textContent = file ? file.name : "oaks.csv";
      get("count").textContent = data.rows.length.toLocaleString(es?"es-ES":"en-US") + t(" muestras"," samples");
      get("source").textContent = local ? t("Archivo local","Local file") : t("Vuelo simulado","Simulated flight");
      message.textContent = data.skipped ? t("Filas omitidas por tiempo inválido o repetido","Skipped invalid or repeated timestamps") + " · " + data.skipped : "";
    } catch (error) {
      if (id !== generation) return;
      message.textContent = !file ? t("No se pudo leer el ejemplo.","Could not load the sample.") :
        error.message === "size" ? t("El CSV supera el límite de tamaño o muestras.","This CSV exceeds the file or sample limit.") :
        t("Usa un CSV de Cometa con tiempo y telemetría válidos.","Choose a Cometa CSV with valid timestamps and telemetry.");
    }
  }
  section.querySelector(".review-tools").hidden = false;
  get("import").onclick = () => input.click();
  get("sample").onclick = close;
  get("advanced").onclick = () => { if (!review) load(null); };
  get("clear").onclick = () => { close(); get("import").focus(); };
  input.onchange = () => {
    const file = input.files[0];
    input.value = "";
    if (file) load(file);
  };
  section.ondragover = event => {
    if (event.dataTransfer.types.includes("Files")) {
      event.preventDefault();
      section.classList.add("receiving");
    }
  };
  section.ondragleave = event => { if (!section.contains(event.relatedTarget)) section.classList.remove("receiving"); };
  section.ondrop = event => {
    event.preventDefault();
    section.classList.remove("receiving");
    if (event.dataTransfer.files.length === 1) load(event.dataTransfer.files[0]);
    else message.textContent = t("Elige un único CSV.","Choose one CSV file.");
  };
}
