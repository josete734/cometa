import { createReadStream, existsSync, readdirSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import tailwindcss from '@tailwindcss/vite'
import type { Plugin } from 'vite'
import { defineConfig } from 'vitest/config'

const CRATE = resolve(import.meta.dirname, '../crates/cometa')
/** The simulated world, which the core lends when the app runs. */
const WORLD = resolve(import.meta.dirname, '../crates/core/assets')
/** A debug Cometa to develop against: COMETA_UI='http://127.0.0.1:PORT/SECRET/' pnpm dev */
const APP = process.env.COMETA_UI && new URL(process.env.COMETA_UI)

/** The language files of the app, as the core serves them: Spanish text to translation. */
function catalog(lang: string): Record<string, string> {
  const column = ['es', 'en', 'fr', 'de', 'ru', 'ca', 'zh'].indexOf(lang)
  const folder = `${CRATE}/assets/i18n/`
  const rows = readdirSync(folder).flatMap((file) => readFileSync(folder + file, 'utf8').split('\n'))
  return Object.fromEntries(rows.map((row) => row.split('\t')).map((cells) => [cells[0], cells[column]]))
}

function standIn(): Plugin {
  return {
    name: 'cometa-without-a-core',
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const path = (req.url ?? '').split('?')[0]
        const lang = /^\/i18n\/(\w+)\.json$/.exec(path)?.[1]
        if (lang) return void res.end(JSON.stringify(catalog(lang)))
        const sheet = path.startsWith('/world/') && resolve(WORLD, path.slice(7))
        if (sheet && existsSync(sheet)) return void createReadStream(sheet).pipe(res)
        // Without a core there are no maps: an empty tile is not an error.
        if (path === '/tiles/world') return void res.end('{"type":"FeatureCollection","features":[]}')
        // A known-empty square for the isolated Meteor fixture. A missing
        // square stays unknown on every other page, including development.
        if (path.startsWith('/tiles/footprints/') && /[?,=]urban(?:,|&|$)/.test(req.headers.referer ?? ''))
          return void res.end('{"extent":4096,"limited":false,"parts":[]}')
        if (path.startsWith('/tiles/')) return void res.writeHead(204).end()
        next()
      })
    },
  }
}

export default defineConfig({
  // The address of the page carries a secret folder, so everything is relative to it.
  base: './',
  // Fonts and pictures are already in the binary: the app serves them next to the bundle.
  publicDir: `${CRATE}/assets`,
  plugins: [tailwindcss(), APP ? [] : standIn()],
  oxc: { jsx: { runtime: 'automatic', importSource: 'preact' } },
  // Vitest empties the style sheets it is not told to read, and one test measures the palette.
  test: { css: { include: /app\.css/ } },
  // The offline server embeds a flat directory. Keep the local log decoder
  // alongside app.js even when Vite emits a separate worker entry point.
  worker: {
    format: 'es',
    rolldownOptions: { output: { entryFileNames: '[name].js', chunkFileNames: 'worker-[name].js' } },
  },
  build: {
    copyPublicDir: false,
    outDir: `${CRATE}/assets/ui`,
    emptyOutDir: true,
    target: ['chrome120', 'safari17'],
    license: { fileName: 'interface-licenses.md' },
    // Fixed names: the bundle is committed so that `cargo build` needs no Node.
    rollupOptions: {
      output: {
        entryFileNames: 'app.js',
        chunkFileNames: '[name].js',
        assetFileNames: '[name][extname]',
      },
    },
  },
  server: APP
    ? {
        proxy: {
          // What the core serves: its first folder is the name each zone lends (`Host::lend`).
          '^/(ws|i18n|world|mini|tiles|airspace|flight|model|sheet|scene)(/|$|\\?)': {
            target: APP.origin,
            changeOrigin: true,
            ws: true,
            rewrite: (path) => APP.pathname.slice(0, -1) + path,
          },
        },
      }
    : {},
})
