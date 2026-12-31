// Every screen with pretend data, in the seven languages and at five sizes:
// nothing cut, covered or outside, no control without a name and no errors.
// And the colors of the video, painted by the graphics card, are the exact ones.
//   pnpm screens [640x400] [text in the address | whole addresses, as in the list below]
import { createServer } from 'vite'
import { openChrome, PROBE, READY } from './chrome.mjs'

// The first one is the smallest page there is: a handheld with the largest text.
const SIZES = ['640x400', '800x500', '960x600', '1280x800', '1920x1080']
const LANGUAGES = ['es', 'en', 'fr', 'de', 'ru', 'ca', 'zh']
const SCREENS = [
  'flying',
  'ground',
  'ground,blocked',
  'flying,confirm',
  'flying,confirm,keys',
  'flying,low,vision,rec,inset',
  'flying,lost,toast',
  'flying,viewer',
  'flying,observer',
  'flying,observer,viewer',
  'flying,observer,meteor',
  'sim,meteor,flow',
  'sim,meteor,flow,collecting',
  'sim,meteor,flow,repeated',
  'flying,paused',
  'flying,paused,workshop,observer',
  'workshop,crossing,offer',
  'workshop,crossing',
  'workshop,crossing,viewer',
  'workshop,crossing,paused',
  'workshop,crossing,failed',
  'workshop,crossing,done',
  'workshop,crossing,retry',
  'workshop,crossing,done,ghost',
  'workshop,crossing,failed,ghost',
  'workshop,crossing,paused,ghost',
  'flying,orbit',
  'flying,orbit,viewer',
  'flying,orbit,paused',
  'flying,orbit,debrief',
  'flying,orbit,debrief,ghost',
  'flying,orbit,debrief,newbest',
  'flying,orbit,paused,ghost',
  'flying,orbit,debrief,rehearsal,ghost',
  'flying,clip',
  'flying,lesson',
  'flying,drill',
  'flying,crashed',
  'flying,route,zone,hold',
  'flying,gusts',
  'whoop',
  'whoop,hot',
  'whoop,lost',
  'whoop,novideo',
  'neo,novideo',
  'mav,maps',
  'ground,mav,maps',
  'mav,maps,viewer',
  'mav,maps,lost',
  'ground&page=connect',
  'ground&page=connect&family=sim',
  'ground,workshop&page=connect&family=sim',
  'ground,full&page=connect',
  'off&page=connect',
  'ground&page=maps',
  'ground,maps&page=maps',
  'off,maps&page=maps',
  'off,maps,plan&page=maps',
  'off,maps,here&page=maps',
  'off,maps,flyby&page=maps',
  'off,maps,flyby,saver&page=maps',
  'off,maps,flyby,saver,urban&page=maps',
  'off,maps,flyby,saver,urban,sticks&page=maps',
  'off,maps,flyby,controller&page=maps',
  'off,maps,flyby,thumbs&page=maps',
  'off,maps,flyby,orbit&page=maps',
  'off,maps,flyby,sweep&page=maps',
  'off,maps,flyby,orbit,stops&page=maps',
  'off,maps,flyby,sweep,stops,practise&page=maps',
  'off,maps,plan,flyby&page=maps',
  'off,maps,plan,circuit,none,flyby&page=maps',
  'off,maps,plan,circuit,none,flyby,practise&page=maps',
  'off,maps,plan,circuit,none,flyby,practise,thumbs&page=maps',
  'off,maps,plan,circuit,none,flyby,practise,pausecourse&page=maps',
  'off,maps,plan,gaps,flyby&page=maps',
  'off,maps,nodata,flyby&page=maps',
  'off&page=connect&family=sim',
  'off,benchlesson&page=connect&family=sim',
  'off,benchlesson,wrong&page=connect&family=sim',
  'off,blackbox&page=connect&family=sim',
  'off,blackbox,example&page=connect&family=sim',
  'off,simcut&page=connect&family=sim',
  'off,simcut,blackbox&page=connect&family=sim',
  'off,simerror&page=connect&family=sim',
  'off,simfailed&page=connect&family=sim',
  'off,simcut,simfailed&page=connect&family=sim',
  'maps,here,long,traffic,many&page=maps',
  'nosaved,noplace,nodata,here&page=maps',
  'maps,reading&page=maps',
  'maps,download,done&page=maps',
  'maps,download,downloading&page=maps',
  'maps,download,failed,nofit&page=maps',
  'maps,download,route&page=maps',
  'off,maps,download,centered&page=maps',
  'off,maps,download,centered,done,flyby&page=maps',
  'off,maps,download,centered,lidar&page=maps',
  'off,maps,lidar,flyby&page=maps',
  'maps,plan&page=maps',
  'maps,plan,empty&page=maps',
  'maps,plan,plans&page=maps',
  'maps,plan,long&page=maps',
  'maps,plan,point&page=maps',
  'maps,plan,flight&page=maps',
  'maps,plan,grid&page=maps',
  'maps,plan,shallow,ready&page=maps',
  'maps,plan,blocked&page=maps',
  'maps,plan,sending&page=maps',
  'maps,plan,review&page=maps',
  'maps,plan,nohome&page=maps',
  'maps,plan,nohome,review&page=maps',
  'maps,plan,position&page=maps',
  'maps,plan,ask&page=maps',
  'maps,plan,none&page=maps',
  'maps,plan,example&page=maps',
  'maps,plan,computing&page=maps',
  'maps,compare&page=maps',
  'compare,alone&page=maps',
  'maps,forest&page=maps',
  'maps,forest,result&page=maps',
  'maps,forest,busy&page=maps',
  'maps,forest,nosheets&page=maps',
  'ground&page=flights',
  'ground,open&page=flights',
  'ground,nodata&page=flights',
  'ground,reading&page=flights',
  'ground,thousands&page=flights',
  'ground,recording,journaloff,recovering&page=flights',
  'ground,open,novideo&page=flights',
  'ground,open,mixed&page=flights',
  'ground,open,mixed,table&page=flights',
  'ground,open,nogps&page=flights',
  'ground,open,blank&page=flights',
  'ground,failed&page=flights',
  'ground,opening&page=flights',
  'ground,open,report&page=flights',
  'ground,open,broken&page=flights',
  'flying,open&page=flights',
  'flying,vision&page=vision',
  'flying,vision,many,muted&page=vision',
  'flying,vision,nomodel&page=vision',
  'flying,vision,nomodel,other&page=vision',
  'ground,vision,novideo&page=vision',
  'flying,vision,verror&page=vision',
  'flying,vision,voff&page=vision',
  'ground,vision,novideo,gpu&page=vision',
  'flying,vision,gpu,blocked&page=vision',
  'flying,vision,gpuload&page=vision',
  'flying,vision,gputry&page=vision',
  'flying,vision,gpuon&page=vision',
  'flying,vision,gpurestart&page=vision',
  'flying,vision,models&page=vision',
  'flying,vision,models,tried&page=vision',
  'flying,vision,models,bird,tried&page=vision',
  'flying,vision,models,downloading&page=vision',
  'flying,vision,models,verifying&page=vision',
  'flying,vision,models,measuring&page=vision',
  'flying,vision,models,blocked,damaged,long&page=vision',
  'flying,vision,models,local&page=vision',
  'flying,vision,models,missing&page=vision',
  'flying,vision,models,failed&page=vision',
  'ground&page=assistant',
  'ground,chat,provider,voice&page=assistant',
  'ground,needs,aierror,local-ai,download&page=assistant',
  'ground,aierror&page=assistant',
  'ground,streaming,nokey,listening&page=assistant',
  'airborne,chat,voice&page=assistant',
  'ground&page=settings&at=flight',
  'ground&page=settings&at=pad',
  'ground&page=settings&at=safety',
  'ground&page=settings&at=zones',
  'ground&page=settings&at=video',
  'ground&page=settings&at=practice',
  'ground&page=settings&at=system',
  'ground&page=settings&at=keys',
  'ground&page=settings&at=log',
  'ground,nopad&page=settings&at=pad',
  'ground,nopad,windows&page=settings&at=pad',
  'flying,acro&page=settings&at=flight',
  'ground,checking&page=settings&at=pad',
  'ground,wizard&page=settings&at=pad',
  'ground,wizard,summary&page=settings&at=pad',
  'ground,wizard,calibrate&page=settings&at=pad',
  'ground,steam,unknown,mute,many&page=settings&at=pad',
  'linked,elrs&page=settings&at=pad',
  'sim,meteor&page=settings&at=practice',
  'sim,meteor,alba&page=settings&at=practice',
  'sim,meteor,loft&page=settings&at=practice',
  'sim,museum&page=settings&at=practice',
  'sim,garage&page=settings&at=practice',
  'ground,long&page=settings&at=practice',
  'ground,available&page=settings&at=system',
  'ground,installing&page=settings&at=system',
  'ground,failed,linked&page=settings&at=system',
  'ground,empty&page=settings&at=log',
  'ground,long,many&page=settings&at=log',
  'linked,elrs&page=settings&at=flight',
  'linked,elrs&page=settings&at=video',
  'linked,elrs&page=settings&at=safety',
  'flying,elrs&page=settings&at=safety',
  'linked,mav&page=settings&at=flight',
  'linked,mav&page=settings&at=safety',
  'ground,quiet&page=settings&at=video',
  'ground,long,many,nogps&page=settings&at=safety',
  'ground&page=settings&at=links',
  'ground,lan,devices,linked,quota&page=settings&at=links',
  'ground,busyport,waiting&page=settings&at=links',
  'ground,tailscale,linked,syncing,cloudfail&page=settings&at=links',
  'ground&page=settings&at=stream',
  'ground,ready,rehearsal&page=settings&at=stream',
  'ground,live&page=settings&at=stream',
  'ground,cut&page=settings&at=stream',
  'ground,stop,rehearsal&page=settings&at=stream',
  'ground,done&page=settings&at=stream',
  'airborne,noimage,bad&page=settings&at=stream',
  'linked,elrs,noimage&page=settings&at=stream',
  'flying,maps&page=autopilot',
  'flying,maps,offline&page=autopilot',
  'flying,maps,offline,indoorplan&page=autopilot',
  'flying,maps,astray&page=autopilot',
  'flying,maps,search&page=autopilot',
  'flying,maps,search,windtrial&page=autopilot',
  'flying,maps,search,windtrial,lag,fullcell&page=autopilot',
  'flying,maps,incidents&page=autopilot',
  'flying,maps,incidents,result&page=autopilot',
  'flying,maps,search,incidents,result&page=autopilot',
  'flying,maps,search,warning&page=autopilot',
  'flying,maps,shape&page=autopilot',
  'flying,maps,draw&page=autopilot',
  'flying,maps,bad&page=autopilot',
  'flying,maps,watch&page=autopilot',
  'flying,maps,circle&page=autopilot',
  'flying,maps,drill,kept&page=autopilot',
  'flying,maps,blocked&page=autopilot',
  'flying,maps,connected&page=autopilot',
  'flying,maps,nomodel,novideo&page=autopilot',
  'flying,maps,review&page=autopilot',
  'flying,maps,review,search&page=autopilot',
  'flying,maps,review,watch&page=autopilot',
  'flying,maps,review,circle&page=autopilot',
  'flying,maps,review,circle,halfway&page=autopilot',
  'flying,maps,review,circle,noscene&page=autopilot',
  'flying,maps,review,search,halfway&page=autopilot',
  'flying,maps,review,refloss&page=autopilot',
  'flying,maps,review,trial&page=autopilot',
  'flying,maps,offline,windtrial&page=autopilot',
  'ground,live&page=connect&family=usb',
  'ground,live,axes&page=connect&family=usb&tab=axes',
  'ground,live,centering&page=connect&family=usb&tab=axes',
  'ground,live,headinghome&page=connect&family=usb&tab=axes',
  'ground,live,holding&page=connect&family=usb&tab=axes',
  'ground,live,axespass&page=connect&family=usb&tab=axes',
  'ground,live,armed&page=connect&family=usb&tab=axes',
  'ground,live,noarmstate&page=connect&family=usb&tab=axes',
  'ground,live,tilted&page=connect&family=usb&tab=axes',
  'ground,live,moved&page=connect&family=usb&tab=axes',
  'ground,live,axesdone&page=connect&family=usb&tab=axes',
  'ground,live&page=connect&family=usb&tab=rc',
  'ground,live,alerts&page=connect&family=usb&tab=rc',
  'ground,live,noarmstate&page=connect&family=usb&tab=rc',
  'ground,live,failsafe&page=connect&family=usb&tab=failsafe',
  'ground,live,unsure&page=connect&family=usb&tab=failsafe',
  'ground,live,nolink&page=connect&family=usb&tab=failsafe',
  'ground,live,passed&page=connect&family=usb&tab=failsafe',
  'ground,live,failed&page=connect&family=usb&tab=failsafe',
  'ground,live,saved&page=connect&family=usb&tab=blackbox',
  'ground,live,download&page=connect&family=usb&tab=blackbox',
  'ground,live,broken&page=connect&family=usb&tab=blackbox',
  'ground,live,noflash&page=connect&family=usb&tab=blackbox',
  'ground,live,checking&page=connect&family=usb&tab=blackbox',
  'ground,live,waiting&page=connect&family=usb',
  'ground,live,reading&page=connect&family=usb',
  'ground,live,armed,old&page=connect&family=usb',
  'ground,live,long&page=connect&family=usb',
  'ground,live,fine&page=connect&family=usb',
  'ground&page=connect&family=usb',
  'ground,noboard&page=connect&family=usb',
  'ground,problem&page=connect&family=usb',
  'ground&page=connect&family=fpv',
  'ground&page=connect&family=fpv&dry',
  'ground,nopad&page=connect&family=fpv&dry',
  'ground,live&page=connect&family=fpv&dry',
]

/** The same picture as each standard writes it, through the code that paints the video. */
const COLORS = `(async () => {
  const { playVideo } = await import('/src/bridge/video.ts')
  const { feed } = await import('/src/bridge/client.ts')
  const canvas = document.createElement('canvas')
  playVideo(canvas, 9, () => {})
  const gl = canvas.getContext('webgl2')
  const bad = []
  const paint = (name, matrix, full, pixels, expected) => {
    feed(Uint8Array.from([0, 0, 0, 0, 4, 0, 2, 0, 9, matrix, full, 0, ...pixels]).buffer)
    const got = new Uint8Array(4)
    gl.readPixels(2, 1, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, got)
    if (expected.some((level, i) => Math.abs(level - got[i]) > 1)) bad.push(name + ' painted ' + got)
  }
  const planes = [128, 128, 128, 128, 128, 128, 128, 128, 90, 200, 90, 200]
  paint('BT.709', 1, 0, planes, [255, 100, 50])
  paint('BT.601', 6, 0, planes, [245, 87, 54])
  paint('BT.2020', 9, 0, planes, [251, 91, 49])
  paint('BT.709 full range', 1, 1, planes, [241, 101, 57])
  paint('RGB', 0, 0, Array.from({ length: 24 }, (_, i) => i * 10), [60, 70, 80])
  return bad
})()`

const isSize = (text) => /^\d+x\d+$/.test(text)
const sizes = process.argv.slice(2).filter(isSize)
const asked = process.argv.slice(2).filter((text) => !isSize(text))
const screens = asked.some((text) => text.includes('page='))
  ? asked
  : SCREENS.filter((screen) => screen.includes(asked[0] ?? ''))
// Screens are fixtures. Never inherit a development proxy to a live cockpit or
// reload the page part way through a language sweep.
delete process.env.COMETA_UI
const server = await createServer({
  logLevel: 'error',
  server: { port: 0, host: '127.0.0.1', hmr: false, watch: null },
})
if (server.config.server.proxy) throw new Error('Screens require an isolated mock server')
await server.listen()
const base = server.resolvedUrls.local[0]
const chrome = await openChrome()
const queue = screens.flatMap((screen) => (sizes.length ? sizes : SIZES).map((size) => [screen, size]))
const found = new Map()
let looked = 0

async function look(screen, size) {
  const page = await chrome.page(...size.split('x'))
  try {
    await page.ask('Page.navigate', { url: `${base}?mock=${screen}` })
    await page.run(READY)
    if (screen.includes(',indoorplan')) {
      await page.run(`(async()=>{
        const bridge=await import('/src/bridge/client.ts')
        const line=Array.from({length:8},(_,i)=>[0,i+1,1.2])
        const rooms={selected:'room',room:[line,line]}
        bridge.setStandIn((name,payload)=>{
          if(name!=='pilot.indoor')throw Error('Unexpected indoor command '+name)
          return {site:'woods',interior:'room',samples:[{t:0,drone:[0,0,1.2]},{t:80,drone:line[7]}],webgl:true,
            end:'clearance',complete:false,reached:7,nearest:0.08,closest:80,solids:[],distance:25}
        })
        bridge.setSlice('pilot',{...bridge.slice('pilot').peek(),site:'woods',rooms})
        const end=performance.now()+4000
        while(!document.querySelector('[data-indoor="room"]')?.textContent.includes('7/8')){
          if(performance.now()>end)throw Error('Indoor editor did not open')
          await new Promise(resolve=>setTimeout(resolve,30))
        }
      })()`)
    }
    if (screen === 'ground,chat,provider,voice&page=assistant') {
      await page.run(`(async()=>{
        const bridge=await import('/src/bridge/client.ts')
        const orders=[]
        bridge.setStandIn((name,payload)=>{if(name==='voice.hold')orders.push(payload.on)})
        const mic=document.querySelector('[data-talk]')
        const wait=async value=>{
          const end=performance.now()+2000
          while(orders.at(-1)!==value){
            if(performance.now()>end)throw Error('Missing microphone transition '+value)
            await new Promise(resolve=>setTimeout(resolve,20))
          }
        }
        for(const target of [window,mic]){
          mic.click()
          await wait(true)
          target.dispatchEvent(new Event(target===window?'blur':'lostpointercapture'))
          await wait(false)
        }
      })()`)
    }
    if (screen.includes(',simcut') || screen.includes(',simfailed') || screen.includes(',simerror')) {
      if (
        !(await page.run(
          "!!document.querySelector('[data-blackbox-open]') && !document.querySelector('[data-bench-lesson]')",
        ))
      )
        throw new Error('The local log reader should be available without training controls')
    }
    if (screen.includes(',flow')) {
      const reading = await page.run("document.querySelector('[data-motion-progress]')?.textContent")
      const expected = screen.includes(',collecting') ? '175/400' : '400/400'
      const empty = ['repeated', 'lost', 'nocues'].some((state) => screen.includes(`,${state}`))
      if (empty ? reading !== '' : !reading?.includes(expected))
        throw new Error('Unexpected image evidence in the motion panel')
    }
    if (screen.includes(',mixed,table')) {
      await page.run('document.querySelector("[data-flight-values]").click()')
      await page.run(READY)
      if (!(await page.run(`document.querySelector('dialog[open]')?.innerText.includes('sobre despegue')`)))
        throw new Error('Missing altitude reference in the flight table')
    }
    if (screen.includes(',blackbox')) {
      await page.run('document.querySelector("[data-blackbox-open]").click()')
      await page.run(READY)
      if (screen.includes(',example')) {
        await page.run('document.querySelector("[data-log-example]").click()')
        await page.run(READY)
        await page.run('document.querySelector("[data-log-align]").click()')
        await page.run(READY)
        if (!(await page.run('document.querySelector("[data-log-offset]")?.dataset.logOffset === "150"')))
          throw new Error('The delayed sensor reference did not align')
      }
    }
    if (screen.includes(',incidents')) {
      await page.run('document.querySelector("[data-incident-lab]").click()')
      await page.run(READY)
      if (screen.includes(',result')) {
        await page.run(`document.querySelector('[data-incident="delay"] [role=switch]').click()`)
        await page.run('document.querySelector("[data-incident-run]").click()')
        await page.run(READY)
        if (!(await page.run('!!document.querySelector("[data-incident-result]")')))
          throw new Error('The incident comparison did not open')
      }
    }
    if (screen.includes(',benchlesson')) {
      await page.run('document.querySelector("[data-bench-lesson]").click()')
      await page.run(READY)
      if (screen.includes(',wrong')) {
        await page.run(`document.querySelector('[data-bench-answer="failed"]').click()`)
        await page.run(READY)
        if (!(await page.run(`!!document.querySelector('[data-bench-verdict="passed"]')`)))
          throw new Error('Missing bench explanation')
      }
    }
    if (screen.includes(',ghost') || screen.includes(',newbest')) {
      await page.run('document.querySelector("[data-challenge-review]").click()')
      await page.run(READY)
      const visible = await page.run('!!document.querySelector("dialog[open] [data-prior-path]")')
      if (visible === screen.includes(',rehearsal')) throw new Error(`Unexpected comparison in ${screen}`)
    }
    if (screen.includes(',windtrial')) {
      await page.run('document.querySelector("[data-wind-trial]").click()')
      await page.run(READY)
      if (!(await page.run('!!document.querySelector("dialog[open] [data-wind-plot]")')))
        throw new Error('The wind comparison did not open')
      if (screen.includes(',lag')) {
        await page.run('document.querySelector(\'[data-wind-delay="400"]\').click()')
        await page.run(READY)
        if (!(await page.run('document.querySelector("dialog[open] table").textContent.includes("+400 ms")')))
          throw new Error('The control delay comparison did not open')
      }
    }
    if (screen.includes(',noscene')) {
      await page.run('document.querySelector("[data-replay-view] label:last-of-type").click()')
      await page.run(READY)
      if (!(await page.run(`!!document.querySelector('[data-replay-view="map"] [role="status"]')`)))
        throw new Error('Review did not fall back to the map')
    }
    if (screen.includes(',flyby')) {
      await page.run('document.querySelector("[data-flyby]").click()')
      await page.run(READY)
      if (!(await page.run('!!document.querySelector("dialog[open]")')))
        throw new Error('The local map viewer did not open')
      if (screen.includes(',urban')) {
        await page.run('document.querySelector("[data-urban-enter]").click()')
        await page.run(READY)
        // The map's first idle event can precede the terrain check at the new viewpoint.
        await page.run(`(async () => {
          const until = performance.now() + 12000
          while (!document.querySelector('[data-urban-start]')) {
            if (performance.now() > until) throw new Error('City exercise did not reach the start')
            await new Promise((resolve) => setTimeout(resolve, 50))
          }
        })()`)
        if (screen.includes(',sticks')) {
          // This mock measures layout. A software GPU can take longer than the
          // 350 ms safety pause between frames. UrbanRun reads performance.now
          // directly, unlike the exercise below which reads the frame timestamp.
          await page.run(`(() => {
            const clock = performance.now.bind(performance)
            const start = clock()
            performance.now = () => start + (clock() - start) / 20
            document.querySelector('[data-urban-start]').click()
          })()`)
          await page.run('document.querySelector("[data-urban-touch]").click()')
          await page.run(READY)
          if ((await page.run('document.querySelectorAll("[data-camera-pad]").length')) !== 2)
            throw new Error('Missing city exercise sticks')
        }
      }
      for (const move of ['orbit', 'sweep']) {
        if (!screen.includes(`,${move}`)) continue
        await page.run(`document.querySelector('[data-move=${move}]').click()`)
        await page.run(READY)
        if (!(await page.run(`document.querySelector('[data-move=${move}]').ariaPressed === "true"`)))
          throw new Error('The camera movement did not open')
      }
      if (screen.includes(',circuit') || screen.includes(',stops')) {
        await page.run('document.querySelector("[data-practice-open]").click()')
        await page.run(READY)
        if (screen.includes(',practise')) {
          // Without a graphics card every frame is late, and the exercise would pause by itself.
          await page.run(`(() => {
            const next = requestAnimationFrame
            let now = performance.now()
            window.requestAnimationFrame = (draw) => next(() => draw((now += 16)))
          })()`)
          await page.run('document.querySelector("[data-practice-resume]").click()')
          await page.run(READY)
          if (screen.includes(',pausecourse')) {
            await page.run('document.querySelector("[data-practice-pause]").click()')
            await page.run(READY)
          }
        }
      }
      if (screen.includes(',controller')) {
        await page.run(`(async () => {
          const { setSlice } = await import('/src/bridge/client.ts')
          const sample = () => setSlice('cameraPad', { slot: 1, generation: 1, at: Date.now(), sticks: [0.6,0,0,0] })
          sample()
          setInterval(sample, 50)
        })()`)
        await page.run(READY)
        await page.run('document.querySelector("[data-camera-controller]").click()')
        await page.run(READY)
      }
      if (screen.includes(',thumbs')) {
        await page.run('document.querySelector("[data-camera-touch]").click()')
        await page.run(READY)
        if ((await page.run('document.querySelectorAll("[data-camera-pad]").length')) !== 2)
          throw new Error('The touch pads did not open')
      }
    }
    for (const lang of LANGUAGES) {
      await page.run(`inLanguage('${lang}')`)
      for (const problem of [...page.problems.splice(0), ...(await page.run(PROBE))]) {
        const where = `${screen} @ ${size}: ${problem}`
        found.set(where, [...(found.get(where) ?? []), lang])
      }
      looked++
    }
  } finally {
    await page.close()
  }
}

try {
  // The first screen also warms Vite up: alone, or every tab would wait for it.
  await look(...queue[0]).catch(() => {})
  found.clear()
  looked = 0
  const video = await chrome.page(640, 400)
  await video.ask('Page.navigate', { url: `${base}?mock=ground` })
  await video.run(READY)
  for (const problem of await video.run(COLORS)) found.set(problem, [])
  await video.close()
  // Do not run several 3D exercises on the software GPU at once.
  const maps = queue.filter(([screen]) => screen.includes(',flyby'))
  const regular = queue.filter(([screen]) => !screen.includes(',flyby'))
  await Promise.all(
    [regular, regular, regular, maps].map(async (work) => {
      while (work.length) {
        const [screen, size] = work.shift()
        // A busy computer can miss an answer: only the second time is it the screen's fault.
        await look(screen, size)
          .catch(() => look(screen, size))
          .catch((error) => found.set(`${screen} @ ${size}: ${error.message}`, []))
      }
    }),
  )
} finally {
  await chrome.close()
  await server.close()
}
for (const [where, langs] of found) console.log(`BAD ${where} [${langs.join(' ')}]`)
console.log(`${looked} screens looked at, ${found.size} problems`)
process.exit(found.size ? 1 : 0)
