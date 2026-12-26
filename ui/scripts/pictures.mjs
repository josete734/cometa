// The pictures of the guides and the film of the web page, taken from the real app, in the
// languages of each one.
//   COMETA_HOME=… CHROME=… node scripts/pictures.mjs PROGRAM OUT_DIR [name-lang…]
// PROGRAM is a debug build: only those run without their window and say their address.
// COMETA_HOME holds the maps of El Encinar (Maps › Download, all of them). It is not touched.
import { spawn } from 'node:child_process'
import { constants, cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const [program, out, ...only] = process.argv.slice(2)
if (!out || !process.env.COMETA_HOME) {
  console.error('usage: COMETA_HOME=… CHROME=… node scripts/pictures.mjs PROGRAM OUT_DIR [name-lang…]')
  process.exit(2)
}
const file = (path) => new URL(path, import.meta.url)
const [HEAD, ...ROWS] = readFileSync(file('../../crates/cometa/assets/i18n/ui.tsv'), 'utf8')
  .split('\n')
  .map((line) => line.split('\t'))

/** The steps press what the Spanish interface says. This is how the others say it. */
const said = (step, lang) => {
  const [, name, words] = /^(click):(.*)$/.exec(step) ?? []
  // A place keeps its name in every language.
  if (!name || words === 'El Encinar') return step
  const row = ROWS.find((row) => row[0] === words)
  if (!row) throw new Error(`«${words}» is not in ui.tsv`)
  return `${name}:${row[HEAD.indexOf(lang)]}`
}

/** Waits for a reading of the cockpit, by its place: a busy computer does not move the picture. */
const at = (place, least) =>
  `until:parseFloat(document.querySelectorAll('footer .num > .sr-only')[${place}].textContent.replace(',', '.')) >= ${least}`
// Over the first oaks, once the help has gone, and on towards the pine by the track.
const FLY = ['ready', 'hold:W', at(0, 5.2), 'drop:W', 'wait:7500', 'hold:ArrowUp', at(3, 8)]
// It brakes and looks at the hill, away from the sun.
const TURN = [at(3, 19), 'drop:ArrowUp', 'hold:D', 'wait:900', 'drop:D', 'wait:1200']
const PHOTO = ['click:Capas', 'click:Foto aérea', 'click:Capas']
// A debug build takes its time to open the sheets of the photo.
const SHEETS = 'wait:20000'
const ROUTE = ['700,520', '760,330', '930,250', '1080,340', '1010,480']
const PICTURES = {
  connect: { langs: ['es', 'en'] },
  cockpit: { demo: true, langs: ['es', 'en', 'ca'], steps: FLY },
  viewer: { demo: true, langs: ['es', 'en'], steps: [...FLY, ...TURN, 'key:F8'] },
  map: { demo: true, langs: ['es', 'en'], steps: [...FLY, 'key:Shift+M', 'wait:1000', ...PHOTO, SHEETS] },
  plan: {
    demo: true,
    langs: ['es', 'en'],
    steps: [
      'key:Shift+M',
      'wait:1500',
      'click:Planificar',
      'wait:1500',
      ...PHOTO,
      ...ROUTE.flatMap((spot) => [`tap:${spot}`, 'wait:500']),
      SHEETS,
    ],
  },
  compare: {
    demo: true,
    langs: ['es', 'en', 'ca'],
    steps: [...FLY, 'key:Shift+M', 'wait:1500', 'click:Comparar', SHEETS],
  },
  flights: { langs: ['es', 'en'], flights: 6, steps: ['key:F4'] },
  flight: {
    langs: ['es', 'en', 'ca'],
    flights: 1,
    steps: [
      'key:F4',
      'wait:1500',
      'tap:500,200',
      'wait:3000',
      'click:Ir a un instante',
      'type:3:14',
      'key:Enter',
    ],
  },
  models: { langs: ['es', 'en'], steps: ['key:F2', 'wait:1000', 'click:Modelos'] },
  autopilot: { demo: true, langs: ['es', 'en'], steps: ['wait:1500', 'key:F10'] },
  review: {
    demo: true,
    langs: ['es', 'en'],
    steps: [
      'wait:1500',
      'key:F10',
      'wait:1500',
      'click:Preparar simulación',
      'wait:1500',
      'click:Iniciar simulación',
      'wait:50000',
      'click:Repasar',
    ],
  },
  settings: { langs: ['es', 'en'], steps: ['key:F7'] },
  pad: { langs: ['es', 'en'], steps: ['key:F5'] },
  safety: { langs: ['es', 'en'], steps: ['key:F7', 'wait:1000', 'click:Seguridad'] },
  stream: { demo: true, langs: ['es', 'en'], steps: [...FLY, 'key:Shift+E'] },
  bench: {
    langs: ['es', 'en'],
    env: { COMETA_BENCH_MOCK: 'demo' },
    steps: [
      'until:document.body.innerText.includes("USB")',
      'click:Banco USB',
      'wait:3000',
      'click:Conectar',
      'wait:5000',
    ],
  },
  demo: {
    demo: true,
    flights: 1,
    film: true,
    langs: ['es', 'en'],
    steps: [
      ...['ready', 'key:Shift+M', 'wait:1000', ...PHOTO, 'click:Planificar', SHEETS, 'key:Shift+M', 'ready'],
      // The cockpit, between two oaks and along the track, and the viewer beyond the pine.
      ...['hold:W', at(0, 4.4), 'drop:W', 'wait:7500', 'film', 'hold:ArrowUp', at(3, 12)],
      ...['hold:A', 'wait:170', 'drop:A', at(3, 31), 'key:F8', 'hold:D', 'wait:420', 'drop:D', 'wait:1900'],
      ...['drop:ArrowUp', 'wait:700'],
      // From the ground, over the pilot.
      ...['hide', 'key:F8', 'key:Escape', 'click:Volver al claro', 'key:C', 'wait:5000', 'show', 'wait:300'],
      ...['hold:W', 'wait:500', 'drop:W', 'hold:ArrowUp', 'wait:1500', 'drop:ArrowUp', 'hold:D', 'wait:500'],
      ...['drop:D', 'wait:300'],
      // The workshop: through the door and under the table.
      ...['hide', 'key:C', 'key:Escape', 'click:Taller', 'click:Continuar', 'ready', 'hold:S', 'wait:420'],
      ...['drop:S', 'wait:7500', 'show', 'wait:200', 'hold:ArrowUp', 'wait:3400', 'drop:ArrowUp', 'wait:500'],
      // A plan.
      ...[
        'hide',
        'key:Escape',
        'click:El Encinar',
        'click:Continuar',
        'key:Shift+M',
        SHEETS,
        'show',
        'wait:400',
      ],
      ...ROUTE.flatMap((spot) => [`tap:${spot}`, 'wait:350']),
      ...['wait:1000', 'hide', 'key:F4', 'ready', 'tap:500,200', SHEETS, 'show', 'wait:500'],
      // A recorded flight.
      ...[660, 730, 800, 870, 940].map((x) => `drag:${x},480>${x + 70},480`),
      'wait:700',
      // The drone follows someone, from the clearing.
      ...['hide', 'key:Escape', 'key:Escape', 'key:Escape', 'click:Volver al claro', 'key:F10', 'ready'],
      ...[
        'click:Preparar simulación',
        'wait:800',
        'click:Iniciar simulación',
        'wait:600',
        'show',
        'wait:5000',
      ],
    ],
  },
}

/** The sample flight and, for a list, a few more cut from it on other days. */
function flights(dir, many) {
  const [head, ...rows] = readFileSync(file('../../docs/examples/oaks.csv'), 'utf8').trim().split('\n')
  const cuts = [
    [0, 273, 1, 0],
    [0, 120, 0.5, 2],
    [0, 230, 1.4, 6],
    [0, 60, 0.3, 6.1],
    [0, 190, 2.1, 13],
    [0, 273, 0.8, 20],
  ]
  for (const [n, [from, to, high, days]] of cuts.slice(0, many).entries()) {
    const lines = rows.slice(from, to).map((row, i, { length }) => {
      const [ts, lat, lon, alt, ...rest] = row.split(',')
      // It comes down in the last ten seconds.
      const low = Math.min(1, (length - 1 - i) / 10)
      return [ts - days * 86400, lat, lon, (alt * high * low).toFixed(1), ...rest].join()
    })
    writeFileSync(join(dir, n ? `oaks-${n + 1}.csv` : 'oaks.csv'), [head, ...lines].join('\n'))
  }
}

const run = (command, args, env) => spawn(command, args, { env: { ...process.env, ...env } })
const ended = (child) => new Promise((resolve) => child.once('exit', resolve))

mkdirSync(out, { recursive: true })
let failed = false
for (const [name, { langs, demo, env, film, flights: many, steps = [] }] of Object.entries(PICTURES))
  for (const lang of langs) {
    if (only.length && !only.includes(`${name}-${lang}`)) continue
    const home = mkdtempSync(join(tmpdir(), 'cometa-pictures-'))
    cpSync(join(process.env.COMETA_HOME, 'maps'), join(home, 'maps'), {
      recursive: true,
      mode: constants.COPYFILE_FICLONE,
    })
    mkdirSync(join(home, 'flights'))
    if (many) flights(join(home, 'flights'), many)
    const app = run(program, demo ? ['--demo'] : [], {
      COMETA_NO_WINDOW: '1',
      COMETA_HOME: home,
      COMETA_FLIGHTS: join(home, 'flights'),
      COMETA_LANG: lang,
      ...env,
    })
    const address = await new Promise((resolve, reject) => {
      app.stderr.on('data', (text) => {
        const found = /http:\/\/\S+/.exec(text)
        if (found) resolve(found[0])
      })
      app.once('exit', () => reject(new Error(`${program} has closed`)))
    })
    app.stdout.resume()
    const walk = run('node', [
      file('drive.mjs').pathname,
      address,
      out,
      film ? '1280x800x1.25' : '1280x800x1.5',
      ...steps.map((step) => said(step, lang)),
      ...(film ? [`cut:${name}-${lang}.mp4`] : ['ready', `shot:${name}-${lang}.webp`]),
    ])
    walk.stdout.pipe(process.stdout)
    walk.stderr.pipe(process.stderr)
    if (await ended(walk)) failed = true
    app.removeAllListeners('exit')
    app.kill()
    await ended(app)
    rmSync(home, { recursive: true, force: true })
  }
process.exit(failed ? 1 : 0)
