import type { ComponentChildren } from 'preact'

/** The column of words and buttons beside the map: it scrolls, its main button does not. */
export function Side({ children, foot }: { children: ComponentChildren; foot?: ComponentChildren }) {
  return (
    <aside class="tight:w-full! flex w-85 compact:w-75 shrink-0 flex-col tight:border-r-0 border-line border-r">
      <div class="min-h-0 flex-1 tight:overflow-visible overflow-y-auto">{children}</div>
      {foot && <div class="foot relative grid shrink-0 grid-cols-1 gap-2 p-5 compact:p-4">{foot}</div>}
    </aside>
  )
}
