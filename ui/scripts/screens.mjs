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
  'flying,paused',
  'flying,paused,workshop,observer',
  'flying,orbit',
  'flying,orbit,viewer',
  'flying,orbit,paused',
  'flying,orbit,debrief',
  'flying,clip',
  'flying,lesson',
  'flying,drill',
  'flying,crashed',
  'flying,route,zone,hold',
  'whoop',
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
  'maps,here,long,traffic,many&page=maps',
  'nosaved,noplace,nodata,here&page=maps',
  'maps,reading&page=maps',
  'maps,download,done&page=maps',
  'maps,download,downloading&page=maps',
  'maps,download,failed,nofit&page=maps',
  'maps,download,route&page=maps',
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
  'ground,long&page=settings&at=practice',
  'ground,available&page=settings&at=system',
  'ground,installing&page=settings&at=system',
  'ground,failed,linked&page=settings&at=system',
  'ground,empty&page=settings&at=log',
  'ground,long,many&page=settings&at=log',
  'linked,elrs&page=settings&at=flight',
  'linked,elrs&page=settings&at=video',
  'linked,elrs&page=settings&at=safety',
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
  'flying,maps,astray&page=autopilot',
  'flying,maps,search&page=autopilot',
  'flying,maps,search,warning&page=autopilot',
  'flying,maps,shape&page=autopilot',
  'flying,maps,draw&page=autopilot',
  'flying,maps,bad&page=autopilot',
  'flying,maps,watch&page=autopilot',
  'flying,maps,drill,kept&page=autopilot',
  'flying,maps,blocked&page=autopilot',
  'flying,maps,connected&page=autopilot',
  'flying,maps,nomodel,novideo&page=autopilot',
  'flying,maps,review&page=autopilot',
  'flying,maps,review,search&page=autopilot',
  'flying,maps,review,watch&page=autopilot',
  'flying,maps,review,refloss&page=autopilot',
  'ground,live&page=connect&family=usb',
  'ground,live,axes&page=connect&family=usb&tab=axes',
  'ground,live,moved&page=connect&family=usb&tab=axes',
  'ground,live,axesdone&page=connect&family=usb&tab=axes',
  'ground,live&page=connect&family=usb&tab=rc',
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
const server = await createServer({ logLevel: 'error', server: { port: 0 } })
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
  await Promise.all(
    Array.from({ length: 4 }, async () => {
      while (queue.length) {
        const [screen, size] = queue.shift()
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
