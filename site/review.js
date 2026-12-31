// Shared by the public demo, the embedded panel and the Cloudflare worker.
// This module has no storage or network access. Only the caller loads a flight.
'use strict';
globalThis.CometaReview = (() => {
  const valid = Number.isFinite;
  const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
  const position = r => valid(r.lat) && valid(r.lon) && Math.abs(r.lat) <= 90 && Math.abs(r.lon) <= 180 &&
    (Math.abs(r.lat) >= 1e-6 || Math.abs(r.lon) >= 1e-6);
  const maxBytes = 16 * 1024 * 1024;
  const maxRows = 100000;
  // Same numeric schema, acquisition order and expiry as core/replay.rs.
  function readCsv(text) {
    if (text.length > maxBytes) throw Error('size');
    const end = text.indexOf('\n');
    if (end < 0 || end > 65536) throw Error('format');
    const columns = text.slice(0, end).split(',').map(s => s.trim());
    const timeKey = columns.includes('ts') ? 'ts' : 'ts_ms';
    if (!columns.includes(timeKey) || new Set(columns).size !== columns.length) throw Error('format');
    const idx = Object.fromEntries(columns.map((key,i) => [key,i]));
    const rows = [];
    let last = -Infinity, skipped = 0, any = false, segment = false;
    for (let i = end + 1; i < text.length;) {
      const next = text.indexOf('\n', i);
      const line = text.slice(i, next < 0 ? text.length : next).trim();
      i = next < 0 ? text.length : next + 1;
      if (!line) continue;
      if (line.length > 65536 || rows.length + skipped >= maxRows) throw Error('size');
      const cells = line.split(',', columns.length);
      const number = key => {
        const s = cells[idx[key]]?.trim();
        if (!s || !/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[Ee][+-]?\d+)?$/.test(s)) return undefined;
        return valid(+s) ? +s : undefined;
      };
      const t = number(timeKey) / (timeKey === 'ts' ? 1 : 1000);
      if (!valid(t) || t <= last || t < 0 || t >= 253402300800) { skipped++; continue; }
      const r = {t};
      const age = Math.max(-1, number('link_age_ms') ?? -1, number('osd_age_ms') ?? -1);
      if (age >= 0) r.age = age;
      if (age <= 1000) {
        const gps = {lat:number('lat'), lon:number('lon')}, sats = number('sats');
        if (position(gps) && (idx.sats === undefined || (Number.isInteger(sats) && sats > 0 && sats <= 255))) Object.assign(r,gps);
        r.alt = number('alt_m');
        r.speed = number('speed_ms');
        const b = number('batt_soc');
        if (b >= 0 && b <= 100) r.batt = b;
      }
      any ||= [r.alt,r.speed,r.batt,r.age].some(valid);
      segment ||= t-last<=5 && position(r) && position(rows.at(-1));
      last = t;
      rows.push(r);
    }
    if (rows.length < 2 || (!any && !segment)) throw Error('format');
    const origin = rows[0].t;
    for (const r of rows) r.t -= origin;
    return {rows, skipped};
  }

  function indexAt(rows, time) {
    let a = 0, b = rows.length - 1;
    while (a < b) {
      const m = (a + b + 1) >> 1;
      if (rows[m].t <= time) a = m;
      else b = m - 1;
    }
    return a;
  }

  function analyse(rows) {
    const stats = {};
    for (const key of ['alt','speed','batt','age']) {
      const range = {min:Infinity,max:-Infinity};
      for (const r of rows) {
        if (!valid(r[key])) continue;
        if (r[key] < range.min) { range.min = r[key]; range.low = r; }
        if (r[key] > range.max) { range.max = r[key]; range.high = r; }
      }
      if (range.high) stats[key] = range;
    }
    // Local north-up projection. Do not join missing fixes or long gaps.
    const fixes = rows.filter(position);
    const paths = [], points = new Map();
    let distance = 0, leg, prev;
    if (fixes.length) {
      const home = fixes[0], k = Math.cos(home.lat * Math.PI / 180);
      for (const r of rows) {
        if (!position(r)) { prev = null; continue; }
        const x = ((r.lon - home.lon + 540) % 360 - 180) * 111320 * k;
        const y = (home.lat - r.lat) * 111320;
        if (!prev || r.t - prev.t > 5) { leg = []; paths.push(leg); }
        else distance += Math.hypot(x - prev.x,y - prev.y);
        prev = {x,y,t:r.t,alt:r.alt};
        leg.push(prev);
        points.set(r,prev);
      }
    }
    return {paths,points,distance,stats};
  }

  const glyphs = {
    map:'M3 5l6-3 6 3 6-3v17l-6 3-6-3-6 3z M9 2v17M15 5v17',
    chart:'M2 12h5l3-9 4 18 3-9h5', battery:'M3 6h16v12H3z M22 10v4M7 10v4M11 10v4M15 10v4',
    plus:'M5 12h14M12 5v14', minus:'M5 12h14', fit:'M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5',
    play:'M7 4l13 8-13 8z', pause:'M7 5h3v14H7z M14 5h3v14h-3z',
    jump:'M6 18L18 6M6 6h12v12', pin:'M9 21V4m0 1q4-3 7 0l5-1v9l-5 1q-3-3-7 0M5 21h8',
    back:'M5 5v14M19 5L8 12l11 7z', arrow:'M4 12h16M14 6l6 6-6 6'
  };
  function icon(key) {
    return '<svg aria-hidden="true" viewBox="0 0 24 24" fill="'+(['play','pause'].includes(key)?'currentColor':'none')+'" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="'+glyphs[key]+'"/></svg>';
  }
  function timeText(t) {
    const whole = Math.floor(t + 1e-6);
    return [Math.floor(whole / 60),whole % 60].map(v=>String(v).padStart(2,'0')).join(':');
  }

  // A decorative dot screen, kept separate from the GPS path and the scale.
  function texture(ctx, w, h) {
    const step = w > 500 ? 5 : 4;
    for (let j = 0; j < h; j += step) {
      for (let i = 0; i < w; i += step) {
        const x = i/w, y = j/h;
        const f = Math.sin(14*x+6*y+Math.sin(y*12)) + .72*Math.cos(21*y-8*x) + .29*Math.sin(52*x+17*y) + .11*Math.sin(87*y+61*x);
        const mask = Math.min(1, y*6, (1-y)*6)*Math.min(1,x*8,(1-x)*8);
        ctx.globalAlpha = (.065 + Math.max(0, f + .6)*.102) * mask;
        ctx.fillStyle = '#c9c4bb';
        ctx.beginPath();
        ctx.arc(i,j,.64+Math.max(0,f+.7)*.23,0,Math.PI*2);
        ctx.fill();
      }
    }
    ctx.globalAlpha = 1;
  }
  function canvas2d(el) {
    const w=el.clientWidth, h=el.clientHeight;
    const dpr=Math.min(2,window.devicePixelRatio || 1);
    el.width=Math.round(w*dpr); el.height=Math.round(h*dpr);
    const ctx=el.getContext('2d');
    ctx.scale(dpr,dpr);
    return {ctx,w,h};
  }
  function mount(root, rows, {spanish = document.documentElement.lang === 'es', start, open, onTime} = {}) {
    const t = (es,en) => spanish ? es : en;
    const num = new Intl.NumberFormat(spanish ? 'es-ES':'en-US',{maximumFractionDigits:1});
    const fmt = n => !valid(n) ? '—' : Math.abs(n)>=100000 ? n.toExponential(1) : num.format(n);
    const {paths,points,distance,stats} = analyse(rows);
    const end = rows.at(-1).t;
    if (!valid(end) || end<=0 || (!Object.keys(stats).length && !paths.some(leg=>leg.length>1))) throw Error('format');
    const names = {alt:t('Altitud','Altitude'),speed:t('Velocidad','Speed'),batt:t('Batería','Battery'),age:t('Edad del dato','Data age')};
    const units = {alt:'m',speed:'m/s',batt:'%',age:'ms'};
    const metrics = Object.keys(names);
    const labels = {alt:t('Altitud máxima','Peak altitude'),speed:t('Velocidad máxima','Top speed'),batt:t('Batería mínima','Lowest battery'),age:t('Mayor retraso','Max data age')};
    const marks = metrics.filter(k=>stats[k]).map(k=>({key:k,row:k==='batt'?stats[k].low:stats[k].high})).sort((a,b)=>a.row.t-b.row.t);
    const gps = paths.some(leg=>leg.length>1);
    const tilt = gps && stats.alt && [...points.keys()].every(r=>valid(r.alt));
    let metric = metrics.find(k=>stats[k]) || 'alt';
    let cursor = clamp(start || 0,0,end), rate = 1, frame = 0, last = 0, zoom = 1, angle = false;
    let selected, current, project, reference, offsetX=0, offsetY=0;
    const find = s=>root.querySelector(s);
    const all = s=>[...root.querySelectorAll(s)];
    const btn = (role,label,glyph) => '<button type="button" class="rv-'+role+'" title="'+label+'" aria-label="'+label+'">'+icon(glyph)+'</button>';
    const heading = (glyph,label)=>'<strong><span class="rv-symbol">'+icon(glyph)+'</span>'+label+'</strong>';
    const metricButton = k=>'<button type="button" data-metric="'+k+'" '+(stats[k]?'':'disabled')+'><span>'+names[k]+'</span><b>—</b><small>'+units[k]+'</small><output></output><canvas aria-hidden="true"></canvas></button>';
    const jump = ({key,row},i)=>'<button type="button" data-mark="'+i+'"><i></i><span>'+labels[key]+'</span><b>'+fmt(row[key])+' '+units[key]+'</b><time>'+timeText(row.t)+'</time>'+icon('jump')+'</button>';
    // All interpolated copy is fixed or numerical. Caller-owned titles never enter this template.
    root.innerHTML = [
      '<div class="rv-deck"><section class="rv-map">',
      '<div class="rv-head">'+heading('map',t('Trayectoria','Flight path'))+'<span class="rv-distance">'+(gps ? fmt(distance>=1000?distance/1000:distance)+(distance>=1000?' km':' m'):'')+'</span>',
      tilt?'<div class="rv-toggle"><button type="button" aria-pressed="true">2D</button><button type="button" aria-pressed="false">3D</button></div>':'','</div>',
      '<div class="rv-field"><canvas class="rv-base" aria-hidden="true"></canvas><canvas class="rv-route" role="img"></canvas>',
      '<div class="rv-marker" hidden><i></i><b></b></div><div class="rv-north" aria-hidden="true">N<span>↑</span></div>',
      '<div class="rv-scale"></div><div class="rv-zoom">',btn('plus',t('Acercar','Zoom in'),'plus'),btn('fit',t('Encuadrar','Fit route'),'fit'),btn('minus',t('Alejar','Zoom out'),'minus'),'</div>',
      '</div>',
      '<div class="rv-transport">',btn('start',t('Volver al inicio','Restart'),'back'),btn('play',t('Reproducir','Play'),'play'),
      '<time class="rv-time"></time><input class="rv-seek" aria-label="'+t('Posición en el vuelo','Flight position')+'" type="range" min="0" max="'+end+'" step="any"><time>'+timeText(end)+'</time>',
      '<button class="rv-rate" type="button" aria-label="'+t('Velocidad de reproducción','Playback speed')+' 1×">1×</button></div></section>',
      '<div class="rv-stats" role="group" aria-label="'+t('Elegir gráfica','Choose chart')+'">'+metrics.map(metricButton).join('')+'</div>',
      '<section class="rv-trace"><div class="rv-head">'+heading('chart',t('Telemetría','Telemetry'))+'<span class="rv-key"></span><select aria-label="'+t('Magnitud de la gráfica','Chart metric')+'">'+metrics.map(k=>'<option value="'+k+'" '+(stats[k]?'':'disabled')+'>'+names[k]+'</option>').join('')+'</select></div>',
      '<div class="rv-reference"><button type="button" aria-pressed="false"></button><span></span></div>',
      '<div class="rv-plot"><canvas aria-hidden="true"></canvas><span class="rv-anchor" hidden></span><span class="rv-rule"><b></b></span></div><div class="rv-axis"></div></section>',
      '<section class="rv-events"><div class="rv-head">'+heading('battery',t('Batería','Battery'))+'<span class="rv-now"></span></div>',
      '<div class="rv-energy"><div><b>—</b><small> %</small><span></span></div><div class="rv-cells" aria-hidden="true">'+'<i></i>'.repeat(100)+'</div></div>',
      '<div class="rv-head rv-marks-title">'+heading('pin',t('Momentos clave','Highlights'))+'<span>'+marks.length+'</span></div>',
      '<div class="rv-jumps">'+marks.map(jump).join('')+'</div>',
      open?'<button class="rv-open" type="button">'+t('Abrir vuelo aquí','Open flight here')+icon('arrow')+'</button>':'',
      '</section></div>'
    ].join('');
    const marker = find('.rv-marker'), seek = find('.rv-seek'), play = find('.rv-play'), field = find('.rv-field');
    const route = find('.rv-route'), plot = find('.rv-plot'), rule = find('.rv-rule');
    const cells = all('.rv-cells i'), values = all('.rv-stats b');
    const buttons = all('[data-metric]');
    const hasMetrics = marks.length > 0;
    find('.rv-deck').classList.toggle('rv-gps-only',!hasMetrics);
    if (!stats.batt) {
      find('.rv-energy').hidden = true;
      find('.rv-events .rv-head').hidden = true;
    }
    if (!gps && hasMetrics) {
      find('.rv-deck').classList.add('rv-no-gps');
      find('.rv-map .rv-head').hidden = field.hidden = true;
      const title = find('.rv-trace strong');
      title.append(document.createTextNode(t(' · Sin GPS',' · No GPS')));
      find('.rv-trace').append(find('.rv-transport'));
      find('.rv-map').hidden = true;
    }
    route.setAttribute('aria-label', gps ? t('Ruta GPS en metros. Usa el control de tiempo para recorrerla.','GPS route in metres. Use the timeline to explore it.') : t('Sin GPS','No GPS'));
    find('.rv-axis').innerHTML = [0,.25,.5,.75,1].map(f=>'<time>'+timeText(f*end)+'</time>').join('');
    if (open) find('.rv-open').onclick = () => open(cursor);
    function drawRoute() {
      const {ctx,w,h} = canvas2d(route);
      if (!gps || !w || !h) return;
      const marginX = Math.min(w*.16,80), marginY = Math.min(46,h*.2);
      let xmin=Infinity,xmax=-Infinity,ymin=Infinity,ymax=-Infinity;
      const Y = p => angle ? p.y*.56-(p.alt-stats.alt.min)*.83 : p.y;
      for (const p of points.values()) {
        xmin=Math.min(xmin,p.x); xmax=Math.max(xmax,p.x);
        ymin=Math.min(ymin,Y(p)); ymax=Math.max(ymax,Y(p),angle?p.y*.56:-Infinity);
      }
      const scale = zoom*Math.min((w-marginX*2)/Math.max(xmax-xmin,1),(h-marginY*2)/Math.max(ymax-ymin,1));
      const X = p => w/2+(p.x-(xmin+xmax)/2)*scale;
      const Z = p => h/2+(Y(p)-(ymin+ymax)/2)*scale;
      if (current && zoom>1) {
        offsetX = clamp(w/2-X(current),-(zoom-1)*w/2,(zoom-1)*w/2);
        offsetY = clamp(h/2-Z(current),-(zoom-1)*h/2,(zoom-1)*h/2);
      } else offsetX=offsetY=0;
      project = p=>[X(p)+offsetX,Z(p)+offsetY];
      const unit=10**Math.floor(Math.log10(68/scale));
      const len = [5,2,1].map(f=>unit*f).find(l=>l*scale<=70) || unit;
      const bar=find('.rv-scale');
      bar.style.width = (len*scale)+'px';
      bar.textContent = len<1?fmt(len*100)+' cm':len>=1000?fmt(len/1000)+' km':fmt(len)+' m';
      const track = (floor=false) => {
        ctx.beginPath();
        for (const leg of paths) {
          let prev;
          for (const p of leg) {
            const [x,y]=project(p);
            const py=floor ? y+(p.alt-stats.alt.min)*.83*scale : y;
            if (!prev) ctx.moveTo(x,py);
            else if (p===leg.at(-1) || Math.hypot(x-prev[0],py-prev[1])>=.55) ctx.lineTo(x,py);
            else continue;
            prev=[x,py];
          }
        }
      };
      ctx.lineJoin='round';ctx.lineCap='round';
      if (angle) {
        track(true);ctx.lineWidth=1;ctx.strokeStyle='#88869e';ctx.setLineDash([3,5]);ctx.stroke();ctx.setLineDash([]);
        ctx.beginPath();
        for (const leg of paths) for(let j=0;j<leg.length;j+=Math.max(1,Math.ceil(points.size/50))) {
          const p=leg[j], [x,y]=project(p);ctx.moveTo(x,y);ctx.lineTo(x,y+(p.alt-stats.alt.min)*.83*scale);
        }
        ctx.strokeStyle='#ff794048';ctx.stroke();
      }
      track();
      for (const [width,color] of [[22,'#ff5a2a08'],[11,'#ff5a2a16'],[6,'#ff5a2a46'],[3.4,'#ff5a2a'],[1.4,'#ffd5be']]) {
        ctx.strokeStyle=color;ctx.lineWidth=width;ctx.stroke();
      }
      const pin = (p,size) => {
        const [x,y]=project(p);
        ctx.beginPath();ctx.arc(x,y,size,0,Math.PI*2);ctx.fillStyle='#181512';ctx.fill();
        ctx.lineWidth=1.6;ctx.strokeStyle='#ffe8dc';ctx.stroke();
      };
      let previous;
      for(const p of points.values()) {
        const [x,y]=project(p);
        if (!previous || Math.hypot(x-previous[0],y-previous[1])>48) {pin(p,2.1);previous=[x,y];}
      }
      const occupied=[];
      function label(p,name) {
        const [x,y] = project(p);
        if (x<10 || y<8 || x>w-10 || y>h-8) return;
        ctx.font='500 12px '+getComputedStyle(root).fontFamily;
        const width=ctx.measureText(name).width+18;
        for (const [left,top] of [[x-width/2,y-39],[x-width/2,y+14],[x+14,y-13],[x-width-14,y-13]]) {
          const l=clamp(left,6,w-width-6);
          if(top<3 || top>h-30 || (l+width>w-60 && top>h-133) || (l<90 && top>h-50)) continue;
          if(occupied.some(([a,b,c])=>l+width+5>a && l<a+c+5 && Math.abs(top-b)<31))continue;
          occupied.push([l,top,width]);
          ctx.fillStyle='#111111f5';ctx.strokeStyle='#414141';ctx.lineWidth=1;
          ctx.beginPath();ctx.roundRect(l,top,width,25,7);ctx.fill();ctx.stroke();
          ctx.fillStyle='#e2e1ed';ctx.fillText(name,l+9,top+17);break;
        }
        pin(p,4.4);
      }
      label(paths[0][0],t('Inicio','Start'));
      for(const {row,key} of marks) {
        if (!points.has(row) || !['speed','alt'].includes(key)) continue;
        label(points.get(row), fmt(row[key])+' '+units[key]);
      }
    }

    function chart(canvas,k,mini) {
      const {ctx,w,h}=canvas2d(canvas);
      if (!w || !h || !stats[k]) return;
      const count=Math.max(2,Math.floor(w/(mini?5:7)));
      const step=w/count;
      const {min,max}=stats[k];
      const floor=mini ? min : Math.min(min,0);
      // One peak per column. Gaps remain unpainted instead of being interpolated.
      const bins=new Array(count);
      for (let i=0;i<rows.length;i++) {
        const r=rows[i];
        if (!valid(r[k])) continue;
        const ix=Math.floor(r.t/end*(count-1));
        const lastIndex=i>0 && valid(rows[i-1][k]) && r.t-rows[i-1].t<=5 ?
          Math.floor(rows[i-1].t/end*(count-1))+1 : ix;
        for (let j=Math.min(lastIndex,ix);j<=ix;j++) bins[j]=Math.max(bins[j]??-Infinity,r[k]);
      }
      for(let i=0;i<count;i++) {
        const value=bins[i];
        if (!valid(value))continue;
        const pct=max===floor ? .5 : (value-floor)/(max-floor);
        const x=step*(i+.5);
        if(mini) {
          ctx.fillStyle=i>count*.7?'#ffaf89':'#60606c';
          ctx.fillRect(x-1,h*(.78-.73*pct),2,h*(.22+.73*pct));
        } else {
          const n=Math.max(1,Math.round(pct*(h-5)/5));
          for(let j=0;j<n;j++) {
            ctx.fillStyle=j===n-1?'#ffe0c9':j>=n-4?'#ff7647':j>=n-6?'#96482b':'#494744';
            ctx.beginPath();ctx.roundRect(x-2,h-5-j*5,4,3.3,1);ctx.fill();
          }
        }
      }
    }
    const select = find('select');
    function changeMetric(k) {
      if(!stats[k])return;
      metric=k;
      select.value=k;
      buttons.forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.metric===k)));
      find('.rv-key').textContent=fmt(stats[k].min)+' – '+fmt(stats[k].max)+' '+units[k];
      chart(find('.rv-plot canvas'),k,false);
      paint(cursor);
    }
    function positionMarker() {
      if (!current || !project || !gps) { marker.hidden=true;return; }
      let [x,y]=project(current);
      const w=field.clientWidth,h=field.clientHeight;
      if (zoom>1 && (x<18 || y<18 || x>w-18 || y>h-18)) {
        drawRoute(); [x,y]=project(current);
      }
      marker.hidden=false;
      marker.style.transform='translate('+Math.round(x)+'px,'+Math.round(y)+'px)';
      marker.classList.toggle('rv-reverse',x>w-110);
      marker.querySelector('b').textContent=timeText(cursor);
    }
    const pin = find('.rv-reference button'), guide=find('.rv-anchor');
    const deltas=all('.rv-stats output');
    const pinText = t('Fijar referencia','Pin reference');
    pin.textContent = pinText;
    pin.onclick = () => {
      stop();
      reference = reference ? null : {time:cursor, sample:selected};
      pin.textContent = reference ? t('Quitar referencia','Clear reference') : pinText;
      pin.setAttribute('aria-pressed',String(!!reference));
      guide.hidden = !reference;
      if (reference) guide.style.left = (reference.time/end*100)+'%';
      find('.rv-deck').classList.toggle('rv-pinned',!!reference);
      paint(cursor);
    };
    function paint(seconds) {
      cursor=clamp(seconds,0,end);
      const i=indexAt(rows,cursor), r=rows[i];
      // The trace and the cursor must agree inside a gap in the recording.
      const sample=cursor>r.t && rows[i+1]?.t-r.t>5 ? null : r;
      const fraction=cursor/end;
      current=points.get(sample);
      positionMarker();
      const label=timeText(cursor);
      find('.rv-time').textContent=label;
      find('.rv-now').textContent=label;
      seek.value=String(cursor);
      seek.style.setProperty('--played',(fraction*100)+'%');
      seek.setAttribute('aria-valuetext',label+' · '+names[metric]+' '+fmt(sample?.[metric])+' '+units[metric]);
      rule.style.left=(fraction*100)+'%';
      rule.classList.toggle('rv-reverse',fraction>.58);
      rule.querySelector('b').textContent=label+' · '+fmt(sample?.[metric])+' '+units[metric];
      pin.disabled=!reference && (!sample || !metrics.some(k=>valid(sample[k])));
      find('.rv-reference span').textContent=reference ?
        timeText(reference.time)+' → '+label : t('Compara dos instantes','Compare two moments');
      deltas.forEach((v,i)=>{
        const k=metrics[i], diff=sample?.[k]-reference?.sample?.[k];
        v.textContent=reference ? (valid(diff) ? 'Δ '+(diff>0?'+':'')+fmt(diff)+' '+(k==='batt'?'pt':units[k]) : 'Δ —') : '';
      });
      if (selected!==sample) {
        selected=sample;
        values.forEach((v,i)=>{v.textContent=fmt(sample?.[metrics[i]]);});
        const batt=sample?.batt;
        find('.rv-energy b').textContent=fmt(batt);
        const used=rows[0].batt-batt;
        find('.rv-energy span').textContent=valid(used)?(used>0?'−':used<0?'+':'')+fmt(Math.abs(used))+' '+t('pt desde el inicio','pt since start'):t('Sin lectura','No reading');
        cells.forEach((cell,i)=>cell.classList.toggle('rv-lit',i<Math.round(batt)));
        all('[data-mark]').forEach((el,i)=>el.classList.toggle('rv-active',sample===marks[i].row));
      }
      onTime?.(cursor);
    }
    function playState(playing) {
      const text=playing?t('Pausar','Pause'):t('Reproducir','Play');
      play.setAttribute('aria-label',text);play.title=text;
      play.innerHTML=icon(playing?'pause':'play');
    }
    function stop() {
      if(frame)cancelAnimationFrame(frame);
      frame=0;last=0;playState(false);
    }
    function scrub(time) {stop();paint(time);}
    function tick(now) {
      if(!root.isConnected || document.hidden) {stop();return;}
      if(last) paint(cursor+(now-last)/1000*rate);
      last=now;
      if(cursor>=end)stop();
      else frame=requestAnimationFrame(tick);
    }
    play.onclick=()=>{
      if(frame){stop();return;}
      if(cursor>=end)paint(0);
      playState(true);
      frame=requestAnimationFrame(tick);
    };
    find('.rv-start').onclick=()=>scrub(0);
    find('.rv-rate').onclick=ev=>{
      rate=rate===8?1:rate*2;
      ev.currentTarget.textContent=rate+'×';
      ev.currentTarget.setAttribute('aria-label',t('Velocidad de reproducción','Playback speed')+' '+rate+'×');
    };
    seek.oninput=()=>scrub(+seek.value);
    seek.onkeydown=e=>{
      if(!['ArrowLeft','ArrowRight','ArrowDown','ArrowUp'].includes(e.key))return;
      e.preventDefault();
      scrub(cursor+(['ArrowLeft','ArrowDown'].includes(e.key)?-1:1)*(e.shiftKey?10:1));
    };
    buttons.forEach(b=>b.onclick=()=>changeMetric(b.dataset.metric));
    select.onchange=()=>changeMetric(select.value);
    all('[data-mark]').forEach((el,i)=>el.onclick=()=>{
      changeMetric(marks[i].key);scrub(marks[i].row.t);
    });
    function fit(value) {
      zoom=clamp(value,1,8);
      find('.rv-minus').disabled=zoom===1;
      find('.rv-plus').disabled=zoom===8;
      drawRoute();positionMarker();
    }
    all('.rv-toggle button').forEach((b,i,group)=>b.onclick=()=>{
      angle=i===1;
      group.forEach(el=>el.setAttribute('aria-pressed',String(el===b)));
      fit(1);
    });
    find('.rv-plus').onclick=()=>fit(zoom*2);
    find('.rv-fit').onclick=()=>fit(1);
    find('.rv-minus').onclick=()=>fit(zoom/2);
    route.onclick=ev=>{
      if(!gps || !project)return;
      const rect=route.getBoundingClientRect();
      let best=28,hit;
      for(const p of points.values()) {
        const [x,y]=project(p),d=Math.hypot(ev.clientX-rect.left-x,ev.clientY-rect.top-y);
        if(d<best){best=d;hit=p;}
      }
      if(hit)scrub(hit.t);
    };
    function seekPlot(e) {
      const rect=plot.getBoundingClientRect();
      scrub(end*(e.clientX-rect.left)/rect.width);
    }
    plot.onpointerdown=e=>{
      if(e.button!==0)return;
      plot.setPointerCapture(e.pointerId);
      seekPlot(e);
    };
    plot.onpointermove=e=>{if(plot.hasPointerCapture(e.pointerId))seekPlot(e);};
    function resize() {
      if(gps) {
        const {ctx,w,h}=canvas2d(find('.rv-base'));
        texture(ctx,w,h);
        fit(zoom);
      }
      buttons.forEach((b,i)=>chart(b.querySelector('canvas'),metrics[i],true));
      changeMetric(metric);
    }
    const observer=new ResizeObserver(resize);
    observer.observe(field);observer.observe(plot);
    const visibility=()=>{if(document.hidden)stop();};
    document.addEventListener('visibilitychange',visibility);
    paint(cursor);
    resize();
    return {stop,destroy(){
      observer.disconnect();
      document.removeEventListener('visibilitychange',visibility);
      stop();root.replaceChildren();
    }};
  }
  return {mount,readCsv,maxBytes,analyse,indexAt,icon};
})();
