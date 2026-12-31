// Offline image test. Export the three .bin files with export_simulator_fields first.
// COMETA_SCENE_EXPORT=/path/to/fields node scripts/landscapes.mjs [width] [--planner | --planner-only] [--weather | --interiors [--tour]]

import assert from 'node:assert/strict'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { build, createServer } from 'vite'
import { openChrome, sleep } from './chrome.mjs'

const root = resolve(process.env.COMETA_SCENE_EXPORT)
const weather = process.argv.includes('--weather')
const indoors = process.argv.includes('--interiors')
const width = Number(process.argv[2] ?? 1280)
const height = Math.round((width * 9) / 16)
const sky = readFileSync('src/assets/sky.webp').toString('base64')
const entry = `
import { createRenderer } from '/src/world/renderer.ts'
import { unpack } from '/src/world/scene.ts'
import { showReplay } from '/src/world/host.ts'
import { setLive, reports } from 'fake-bridge'
import { rotorGraph } from '/src/cockpit/FlightSound.ts'
// Render the actual Web Audio graph to memory. Muting must cut the weather
// bus as well as both motors and the delayed return, on both channels.
window.listen=async function(){
  const ctx=new OfflineAudioContext(2,48000,48000)
  const audio=rotorGraph(ctx)
  audio.update({load:0.66,air:0.8,impact:0,material:0,contacts:0,epoch:1,distance:11,
    closing:5,pan:-0.55,shafts:[295,340,330,406],whoop:true,inside:false,volume:1,
    acoustics:[0.18,0.14,0.3],raining:true})
  const halted=ctx.suspend(0.65).then(()=>{audio.quiet();return ctx.resume()})
  const sound=await ctx.startRendering()
  await halted
  return [0,1].map(c=>{
    const data=sound.getChannelData(c)
    const peak=from=>data.subarray(from).reduce((a,b)=>Math.max(a,Math.abs(b)),0)
    return [peak(0), peak(42000)]
  })
}
window.flightAudio=async poses=>{
 const ctx=new OfflineAudioContext(2,1600*poses.length,48000)
 const audio=rotorGraph(ctx)
 audio.update(poses[0].rotors)
 const events=poses.slice(1).map(({rotors},i)=>ctx.suspend((i+1)/30).then(()=>{
   audio.update(rotors)
   return ctx.resume()
 }))
 events.push(ctx.suspend(poses.length/30-0.03).then(()=>{audio.quiet(0.005);return ctx.resume()}))
 const sound=await ctx.startRendering()
 await Promise.all(events)
 const left=sound.getChannelData(0),right=sound.getChannelData(1)
 const pcm=new Int16Array(left.length*2)
 let peak=0
 for(let i=0;i<left.length;i++){
    peak=Math.max(peak,Math.abs(left[i]),Math.abs(right[i]))
    pcm[i*2]=left[i]*32767
    pcm[i*2+1]=right[i]*32767
 }
 if(!(peak>0.001 && peak<1))throw Error('Bad rotor audio '+peak)
 let data=''
 const bytes=new Uint8Array(pcm.buffer)
 for(let i=0;i<bytes.length;i+=16384)data+=String.fromCharCode(...bytes.subarray(i,i+16384))
 return btoa(data)
}
// Exercise the actual replay canvas and fetch paths without a server or a device.
window.forecast=async function(site,data,sky,interrupt) {
 if(!document.querySelector('base')){
   const base=document.createElement('base')
   base.href='https://sim.invalid/'
   document.head.append(base)
 }
 const field=Uint8Array.from(atob(data),c=>c.charCodeAt(0))
 const cloud=Uint8Array.from(atob(sky),c=>c.charCodeAt(0))
 let used=false
 window.fetch=async url=>{
   if(String(url).endsWith('/scene/test/'+site+'/scene.bin')){
     used=true
     return new Response(field)
   }
   if(String(url).endsWith('.webp'))return new Response(cloud,{headers:{'Content-Type':'image/webp'}})
   throw Error('Unplanned network access')
 }
 const box=document.createElement('div')
 box.style.cssText='width:640px;height:360px'
 document.body.append(box)
 const offline={site,version:'test',quality:2,fast:false,readback:false,rest:16}
 const origin=[0,0,3]
 let frames=0,ended=false
 const leave=showReplay({
   box,offline,onEnd(){ended=true},
   view(){
    return {at:origin,r:[1,0,0],f:[0,1,0],u:[0,0,1],drone:origin,wind:false,walker:null,time:++frames/30,tan:1}
   }
 })
 const tick=()=>new Promise(requestAnimationFrame)
 const start=performance.now()
 while(frames<3 && !ended && performance.now()-start<18000)await tick()
 const canvas=box.querySelector('canvas')
 if(!used||ended||frames<3||!canvas||canvas.width!==640||canvas.classList.contains('invisible'))throw Error('Missing replay '+site)
 if(interrupt){
    setLive({...offline, readback:true})
    await tick()
    await tick()
    if(!ended)throw Error('Replay continued into a recording')
    setLive(null)
 }
 leave()
 box.remove()
 if(reports())throw Error('Forecast leaked to live transport')
 return frames
}
window.draw=async function(data,sky,width,height,views,weather,interior) {
 const file=Uint8Array.from(atob(data),c=>c.charCodeAt(0)).buffer
 const sheet=await createImageBitmap(new Blob([Uint8Array.from(atob(sky),c=>c.charCodeAt(0))],{type:"image/webp"}))
 const field=unpack(file)
 const canvas=document.createElement("canvas")
 canvas.width=width
 canvas.height=height
 const gl=canvas.getContext('webgl2',{alpha:false,antialias:false,depth:false,powerPreference:'high-performance'})
 if(!gl)throw Error('WebGL 2')
 const before=performance.now()
 const renderer=createRenderer(gl,{...field,photos:[],sky:sheet})
 const ready=performance.now()
 window.simFrame=(pose,room=interior)=>{
   renderer.draw({...pose,workshop:true,interior:room,sky:'day',wind:false,walker:null},width,height,null)
   const image=canvas.toDataURL('image/jpeg',0.95).split(',')[1]
   if(gl.getError()||gl.isContextLost()||!image)throw Error('Missing frame: '+room)
   return image
 }
 const frames=[]
 const costs=[]
 const warm=[]
 for(const [x,y,z,heading,angle,fov] of views) {
   const pitch=angle*Math.PI/180
   const yaw=heading*Math.PI/180
   const c=Math.cos(yaw),s=Math.sin(yaw),v=Math.sin(pitch),h=Math.cos(pitch)
   const at=[x,y,z]
   const pose={workshop:!!interior,interior,sky:weather?['day','front','mist','rain'][frames.length]:'day',at,drone:at,r:[c,-s,0],f:[s*h,c*h,v],u:[-s*v,-c*v,h],tan:Math.tan(fov*Math.PI/360),time:3.26,wind:true,walker:null}
   const start=performance.now()
   renderer.draw(pose,width,height,null)
   const pixel=new Uint8Array(4)
   gl.readPixels(width/2,height/2,1,1,gl.RGBA,gl.UNSIGNED_BYTE,pixel)
   const elapsed=performance.now()-start
   const error=gl.getError()
   if(error!==0 || gl.isContextLost() || !pixel.slice(0,3).some(Boolean))throw Error('Empty frame or WebGL error '+error+' '+pixel+' '+renderer.card)
   costs.push(Math.round(elapsed))
   frames.push(canvas.toDataURL('image/jpeg',0.95).split(',')[1])
   if(width>=1920){
    for(let i=1;i<=8;i++){
      const now=performance.now()
      const at=[x+0.12*i,y+0.17*i,z]
      renderer.draw({...pose,at,drone:at,time:pose.time+i/30},width,height,null)
      gl.readPixels(width/2,height/2,1,1,gl.RGBA,gl.UNSIGNED_BYTE,pixel)
      if(gl.getError()||gl.isContextLost())throw Error('WebGL during sustained motion')
      warm.push(performance.now()-now)
    }
   }
 }
 if(interior==='loft' && width<=1280){
   const pose={at:[0,0,1.35],drone:[0,0,1.35],r:[1,0,0],u:[0,0,1],f:[0,1,0],tan:1,time:1}
   const rooms=['loft','museum','garage','room','loft'].map(id=>window.simFrame(pose,id))
   if(rooms[0]!==rooms.at(-1)||new Set(rooms).size!==4)throw Error('Room change reused a stale frame')
   // Compare the same lens, time, seed and final location. Translation alone
   // should expose the nearby furniture differently, except after a restart.
   const slide={...pose,at:[0.18,0,1.35],drone:[0.18,0,1.35],time:1+1/30}
   const moving=window.simFrame(slide)
   const paused=window.simFrame(slide)
   window.simFrame(pose)
   const reset=window.simFrame({...slide,epoch:2})
   if(moving===paused || reset!==paused)throw Error('Translation blur or restart discontinuity')
   for(const room of ['museum','garage','loft']){
     const observer={eye:[0,-2.7,1.65],angles:[0,0,0],whoop:room!=='museum',floor:0,shafts:[380,390,400,410]}
     const pilot=window.simFrame({...pose,observer},room)
     if(pilot===window.simFrame(pose,room))throw Error('Missing ground observer')
   }
 }
 warm.sort((a,b)=>a-b)
 const samples=Array.from(gl.getInternalformatParameter(gl.RENDERBUFFER,gl.RGBA8,gl.SAMPLES))
 return {frames,costs,samples,frameCount:warm.length,median:warm.length?Math.round((warm[warm.length/2-1]+warm[warm.length/2])*5)/10:null,card:renderer.card,prepare:Math.round(ready-before)}
}
`
// Use the planner and trajectories exported by the native binary, including
// the actual map corners. Only scene files can leave the fixture directory.
async function planner(chrome) {
  delete process.env.COMETA_UI
  // The standalone renderer build selects production before these Vite fixtures.
  process.env.NODE_ENV = 'development'
  const server = await createServer({
    logLevel: 'error',
    server: { host: '127.0.0.1', port: 0, hmr: false, watch: null },
    plugins: [
      {
        name: 'offline-simulator',
        enforce: 'pre',
        configureServer(instance) {
          instance.middlewares.use((request, response, next) => {
            const part = /^\/scene\/[0-9a-z.-]+\/(cobre|alba|salina)\/(map\.jpg|pad\.jpg|scene\.bin)$/.exec(
              request.url,
            )
            if (!part) return next()
            response.setHeader(
              'Content-Type',
              part[2] === 'map.jpg' ? 'image/jpeg' : 'application/octet-stream',
            )
            response.end(readFileSync(resolve(root, part[1], part[2])))
          })
        },
      },
    ],
  })
  try {
    assert.ok(!server.config.server.proxy)
    await server.listen()
    const base = server.resolvedUrls.local[0]
    const page = await chrome.page(1280, 800)
    try {
      const until = async (expression) => {
        for (let i = 0; i < 300; i++) {
          if (await page.run(expression)) return
          if (page.problems.length) throw Error(page.problems.join(' / '))
          await sleep(70)
        }
        throw Error(`Timed out: ${expression}`)
      }
      await page.ask('Page.addScriptToEvaluateOnNewDocument', {
        source: "window.WebSocket=new Proxy(WebSocket,{construct(){throw Error('Network disabled')}})",
      })
      await page.ask('Page.navigate', { url: `${base}?mock=flying,maps,offline&page=autopilot&lang=es` })
      await until("!!window.inLanguage && !!document.querySelector('main')")
      const names = Object.keys(shots)
      const setup = async (fixtures) => {
        const bridge = await import('/src/bridge/client.ts')
        window.orders = []
        bridge.setSlice('scene', null)
        let chosen
        bridge.setStandIn((name, payload) => {
          window.orders.push(name)
          if (name === 'sim.site') {
            chosen = fixtures[payload.id]
            bridge.setSlice('pilot', chosen.pilot)
            return null
          }
          if (name === 'pilot.preview') return chosen.forecast
          if (name === 'pilot.indoor') {
            window.indoorDraft = payload
            if (window.editing && payload.room === 'garage' && payload.points.length === 3)
              return new Promise((resolve) => setTimeout(() => resolve(chosen.indoors.garage), 650))
            if (
              payload.speed !== 1.15 ||
              JSON.stringify(payload.points) !== JSON.stringify(chosen.pilot.rooms[payload.room][0])
            )
              throw Error('wrong route')
            return chosen.indoors[payload.room]
          }
          throw Error(`Unexpected order ${name}`)
        })
        window.btn = (text) =>
          Array.from(document.querySelectorAll('button,fieldset label')).find(
            (b) => b.textContent.trim() === text,
          )
      }
      const fixtures = Object.fromEntries(
        names.map((site) => [site, JSON.parse(readFileSync(resolve(root, site, 'trial.json'), 'utf8'))]),
      )
      // Exercise the UHD rehearsal budget alongside the default one.
      fixtures.alba.forecast.quality = 2
      await page.run(`(${setup})(${JSON.stringify(fixtures)})`)
      // Exclude the clock, the sky buttons and the rest of the overlay.
      const centre = async () =>
        (
          await page.ask('Page.captureScreenshot', {
            format: 'png',
            clip: { x: 240, y: 160, width: 800, height: 360, scale: 1 },
          })
        ).data
      for (const site of names) {
        const label = site[0].toUpperCase() + site.slice(1)
        const selector = `btn(${JSON.stringify(label)})`
        await until(`!!${selector}`)
        await page.run(`${selector}.click()`)
        await until(
          "!!btn('Ensayo 3D') && !!document.querySelector('.maplibregl-map[data-idle]') && performance.getEntriesByType('resource').some(e=>e.name.endsWith('/" +
            site +
            "/pad.jpg'))",
        )
        await sleep(220)
        writeFileSync(resolve(root, site, 'planner.jpg'), await page.picture('jpeg'))
        await page.run("btn('Ensayo 3D').click()")
        await until("!!document.querySelector('[data-forecast] canvas:not(.invisible)')")
        await until("Number(document.querySelector('[data-forecast] input').value)>0.1")
        await page.run(`document.querySelector('[data-forecast] button[aria-label="Pausar"]').click()`)
        await page.run(
          `window.bar=document.querySelector('[data-forecast] input');bar.value=Number(bar.max)*0.46;bar.dispatchEvent(new Event('input',{bubbles:true}));bar.dispatchEvent(new Event('change',{bubbles:true}));btn('1×').click()`,
        )
        await sleep(330)
        assert.ok(await page.run("!!btn('2×') && +bar.value > +bar.max*0.4"))
        writeFileSync(resolve(root, site, 'forecast.jpg'), await page.picture('jpeg'))
        const expand = `document.querySelector('[data-forecast] button[aria-label="Pantalla completa"]').click()`
        await page.run(expand)
        await until(
          "!!document.querySelector('dialog:modal[data-forecast]') && document.querySelector('[data-forecast] canvas').width > 1000",
        )
        await sleep(220)
        assert.ok(await page.run("!!document.querySelector('[data-breeze]')?.getClientRects().length"))
        const clear = await centre()
        assert.ok(clear?.length)
        writeFileSync(resolve(root, site, 'expanded.jpg'), await page.picture('jpeg'))
        const paused = await page.run('+bar.value')
        for (const label of ['Nubes', 'Niebla', 'Lluvia', 'Sol']) {
          await page.run(`btn('${label}').click()`)
          await until(`btn('${label}').querySelector('input').checked`)
          await sleep(220)
          assert.equal(await page.run('+bar.value'), paused)
          if (label === 'Niebla') {
            const fog = await page.picture('jpeg')
            assert.notEqual(await centre(), clear, 'Missing fog in paused rehearsal')
            writeFileSync(resolve(root, site, 'fog.jpg'), fog)
          }
        }
        await page.run(expand)
        await until("!document.querySelector('dialog:modal') && +bar.value > +bar.max*0.4")
        await page.run("btn('Mapa').click()")
        await until("!!btn('Ensayo 3D') && !document.querySelector('[data-forecast]')")
      }
      assert.deepEqual(
        await page.run('window.orders'),
        names.flatMap(() => ['sim.site', 'pilot.preview']),
      )
      await page.run("btn('Vuelo en interiores').click()")
      for (const [id, title] of Object.entries({
        room: 'Taller',
        loft: 'Loft',
        museum: 'Museo',
        garage: 'Garaje',
      })) {
        if (id !== 'room') await page.run(`btn('${title}').click()`)
        await until(
          `document.querySelector('[data-indoor="${id}"]')?.textContent.includes('Completado') && !!btn('Ensayo 3D')`,
        )
        writeFileSync(resolve(root, `${id}-plan.jpg`), await page.picture('jpeg'))
        await page.run("btn('Ensayo 3D').click()")
        await until(
          "!!document.querySelector('[data-forecast] canvas:not(.invisible)') && !!btn('Margen mínimo')",
        )
        await page.run("window.dispatchEvent(new Event('blur'))")
        await until(`!!document.querySelector('[data-forecast] button[aria-label="Reproducir"]')`)
        await page.run("btn('Margen mínimo').click()")
        await until(`!!document.querySelector('[data-forecast] button[aria-label="Reproducir"]')`)
        await sleep(200)
        writeFileSync(resolve(root, `${id}-trial.jpg`), await page.picture('jpeg'))
        await page.run("btn('Mapa').click()")
        await until("!!btn('Ensayo 3D') && !document.querySelector('[data-forecast]')")
      }
      await page.run("window.editing=true;btn('Añadir').click()")
      await until(
        `!!document.querySelector('[data-indoor="garage"][aria-busy="true"]') && !!btn('Ensayo 3D')?.disabled && !!document.querySelector('button svg #metres')`,
      )
      await until("window.indoorDraft.points.length===3 && !btn('Ensayo 3D')?.disabled")
      const edited = await page.run('window.indoorDraft')
      await page.run("btn('Exteriores').click()")
      await until("!!btn('Vuelo en interiores')")
      await page.run("btn('Vuelo en interiores').click()")
      await until(`!!document.querySelector('[data-indoor="garage"]') && !!btn('Ensayo 3D')`)
      assert.deepEqual(await page.run('window.indoorDraft'), edited)
      assert.deepEqual(await page.run('window.orders.slice(6)'), Array(6).fill('pilot.indoor'))
      console.log('Autopilot indoors: four plans, cameras, closest pauses and no cockpit orders')
      assert.deepEqual(page.problems, [])
      console.log('Autopilot planner: 3 charts, 3 previews, seek, speed, exit, no flight commands')
    } finally {
      await page.close()
    }
  } finally {
    await server.close()
  }
}

const result = await build({
  configFile: false,
  define: { 'import.meta.url': JSON.stringify('https://sim.invalid/') },
  publicDir: false,
  logLevel: 'error',
  plugins: [
    {
      name: 'sim-camera',
      enforce: 'pre',
      resolveId(id) {
        if (id === 'site-camera') return '\0site-camera'
        if (id === 'fake-bridge' || id.endsWith('/bridge/client')) return '\0fake-bridge'
      },
      load(id) {
        if (id === '\0site-camera') return entry
        if (id === '\0fake-bridge')
          return 'let live=null, count=0;export const useSlice=()=>null,setSlice=()=>{},slice=()=>({peek:()=>live,subscribe:()=>{}}),postBinary=()=>{count++},setLive=s=>{live=s},reports=()=>count'
      },
    },
  ],
  build: {
    write: false,
    minify: false,
    target: 'es2022',
    rolldownOptions: { input: 'site-camera', output: { format: 'iife' } },
  },
})
const source = result.output.find((part) => part.type === 'chunk').code
assert.ok(!source.includes('new WebSocket('), 'Unexpected live bridge')
const chrome = await openChrome()
const launch = [0, 0, 3, -15, -9, 88]
const shots = indoors
  ? {
      loft: [
        [0, -2.62, 1.56, 0, -6, 84],
        [0.65, 1.1, 1.54, -63, -10, 86],
        [-3.97, 5.69, 1.37, 58, -4, 88],
      ],
      museum: [
        [0, -2.58, 1.54, 0, -1, 88],
        [0, 2.52, 1.51, 0, 1, 86],
        [4.16, 4.36, 1.7, -48, -8, 84],
      ],
      garage: [
        [0, -2.17, 1.14, 0, 3, 83],
        [0, 3.55, 0.54, 2, 4, 91],
        [3.56, 0.36, 1.81, -47, -8, 90],
      ],
      room: [
        [0, -1.7, 1.45, 0, 0, 87],
        [0, 4.45, 1.35, -8, -6, 85],
        [0, 5.38, 0.39, 0, 0, 90],
      ],
    }
  : {
      cobre: [[-7, -1, 40, -7, -6, 86], launch, [-7, 55, 47, -12, -23, 76]],
      alba: [[1, -9, 16, -8, 6, 83], launch, [6, 19, 78, 8, -9, 77]],
      salina: [[9, -25, 27, -29, -14, 84], launch, [-32, 15, 12, -27, -3, 78]],
    }
try {
  if (process.argv.includes('--planner') || process.argv.includes('--planner-only')) await planner(chrome)
  if (!indoors && !process.argv.includes('--planner-only') && width <= 1280) {
    const page = await chrome.page(800, 500)
    try {
      await page.run(`${source}\n;void 0`)
      const channels = await page.run('listen()')
      for (const [peak, muted] of channels) assert.ok(peak > 0.001 && peak < 1 && muted < 0.00001)
      console.log('Offline rotor graph, peak and muted', channels)
      for (const site of Object.keys(shots)) {
        const data = readFileSync(resolve(root, site, 'scene.bin')).toString('base64')
        const frames = await page.run(
          `forecast(${[site, data, sky, site === 'salina'].map((x) => JSON.stringify(x)).join(',')})`,
        )
        console.log('Autopilot', site, frames, 'frames')
        if (page.problems.length) throw Error(page.problems.join('\n'))
      }
    } finally {
      await page.close()
    }
  }
  for (const [site, views] of Object.entries(shots)) {
    if (process.argv.includes('--planner-only')) break
    const page = await chrome.page(width, height)
    try {
      const data = readFileSync(resolve(root, indoors ? 'cobre' : site, 'scene.bin')).toString('base64')
      await page.run(`${source}\n;void 0`)
      const { frames, ...report } = await page.run(
        `draw(${[data, sky, width, height, weather ? Array(4).fill(views[0]) : views, weather, indoors ? site : null].map((x) => JSON.stringify(x)).join(',')})`,
      )
      if (page.problems.length) throw Error(page.problems.join('\n'))
      mkdirSync(resolve(root, site), { recursive: true })
      for (const [id, pixels] of frames.entries())
        writeFileSync(
          resolve(root, site, `${weather ? 'sky-' : ''}${width}-${id}.jpg`),
          Buffer.from(pixels, 'base64'),
        )
      console.log(site, width, height, report)
      if (indoors && process.argv.includes('--tour') && site !== 'room') {
        const path = resolve(root, site, 'flight')
        mkdirSync(path, { recursive: true })
        const poses = JSON.parse(readFileSync(resolve(root, site, 'flight.json'), 'utf8'))
        assert.equal(poses.length, 180)
        for (const [index, pose] of poses.entries()) {
          const jpeg = await page.run(`simFrame(${JSON.stringify(pose)})`)
          writeFileSync(resolve(path, `${String(index).padStart(4, '0')}.jpg`), Buffer.from(jpeg, 'base64'))
        }
        const audio = await page.run(`flightAudio(${JSON.stringify(poses)})`)
        writeFileSync(resolve(path, 'rotors.pcm'), Buffer.from(audio, 'base64'))
        console.log(site, poses.length, 'flight frames with stereo motor sound')
      }
    } finally {
      if (page.problems.length) console.log(page.problems.slice(0, 4))
      await page.close()
    }
  }
} finally {
  await chrome.close()
}
