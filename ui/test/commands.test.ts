import { expect, it } from 'vitest'

const pages: Record<string, string> = import.meta.glob(['../src/**/*.{ts,tsx}', '!../src/mock/**'], {
  query: '?raw',
  import: 'default',
  eager: true,
})
// Resolve local string constants in the file that declares them. Seeing a
// name in an unrelated file, comment or test fixture is not a handler.
function expand(source: string, pattern: RegExp) {
  const names = new Map([...source.matchAll(pattern)].map(([, key, value]) => [key, value]))
  return source.replace(/\b[A-Z][A-Z_\d]*\b/g, (name) => names.get(name) ?? name)
}

const core = Object.values(
  import.meta.glob<string>('../../crates/cometa/src/{app,basemap}{,/**/*}.rs', {
    query: '?raw',
    import: 'default',
    eager: true,
  }),
)
  .map((source) => expand(source, /const (\w+): &str = ("[\w.]+");/g))
  .join('\n')

/** A misspelled order would only be found by pressing its button. */
it('asks the core only for things it knows', () => {
  const orders = Object.entries(pages).flatMap(([file, source]) =>
    [
      ...expand(source, /const (\w+) = ('[\w.]+')/g).matchAll(
        /(?<![\w.])(?:ask|call)(?:<[^(]*>)?\(\s*'([\w.]+)'/g,
      ),
    ].map(([, order = '']) => [file.slice(7), order] as const),
  )
  expect(orders.length).toBeGreaterThan(20)
  for (const name of ['maps.meteor', 'blackbox.reference']) {
    expect(orders.some(([, order]) => order === name)).toBe(true)
  }
  const unknown = orders.filter(
    ([, order]) => !new RegExp(`"${order.replaceAll('.', '\\.')}"\\s*(=>|\\||if)`).test(core),
  )
  expect(unknown).toEqual([])
})
