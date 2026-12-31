import type { ComponentChildren } from 'preact'
import { useEffect, useLayoutEffect, useRef } from 'preact/hooks'
import { cx } from '../lib/format'
import { t } from '../lib/t'
import { Button } from './controls'

/** Layers opened by the page itself. Esc closes the last one before it reaches the core. */
const layers: (() => void)[] = []
export function closeLayer(): boolean {
  const close = layers.at(-1)
  close?.()
  return !!close
}

/** While there is a `close`, Esc and B call it: a dialog, a panel or a view inside a page. */
export function useLayer(close: (() => void) | undefined) {
  const last = useRef(close)
  last.current = close
  const open = !!close
  // showModal() transfers focus during layout. Own Escape and B in that
  // same commit, even if a busy renderer delays the first paint.
  useLayoutEffect(() => {
    if (!open) return
    const layer = () => last.current?.()
    layers.push(layer)
    return () => void layers.splice(layers.indexOf(layer), 1)
  }, [open])
}

/**
 * Opens a `<dialog>` over everything. Closed, and not only taken away, it gives
 * the focus back to what opened it: any later than this effect it is already gone.
 */
export function useModal() {
  const ref = useRef<HTMLDialogElement>(null)
  useLayoutEffect(() => {
    const dialog = ref.current
    dialog?.showModal()
    return () => dialog?.close()
  }, [])
  return ref
}

/**
 * Modal over everything. With `onClose`, Esc closes it here; without it, the
 * core owns it (flight confirmations) and also decides what Esc does.
 */
export function Dialog({
  title,
  children,
  actions,
  onClose,
  wide,
}: {
  title: string
  children?: ComponentChildren
  actions?: ComponentChildren
  onClose?: () => void
  wide?: boolean
}) {
  const ref = useModal()
  useLayer(onClose)
  return (
    <dialog ref={ref} aria-label={title} onCancel={(event) => event.preventDefault()}>
      <div
        class={cx(
          'cut cut-16 edge flex max-h-[calc(100vh-48px)] w-[calc(100vw-48px)] flex-col bg-plate',
          wide ? 'max-w-180' : 'max-w-130 tight:max-w-180',
        )}
      >
        <h2 class="display shrink-0 px-7 pt-6 text-d2">{title}</h2>
        <div
          class={cx('grid min-h-0 gap-4 overflow-y-auto px-7 pt-3 text-paper-2', actions ? 'pb-1' : 'pb-6')}
        >
          {children}
        </div>
        {actions && <div class="flex shrink-0 flex-wrap justify-end gap-2 px-7 pt-5 pb-6">{actions}</div>}
      </div>
    </dialog>
  )
}

/** Asks before something that cannot be undone. The focus starts on the way back. */
export function Sure({
  title,
  children,
  yes,
  onYes,
  onClose,
}: {
  title: string
  /** What is lost and what is not. */
  children?: ComponentChildren
  /** Says what it does: «Borrar el mapa», never «Aceptar». */
  yes: string
  onYes: () => void
  onClose: () => void
}) {
  return (
    <Dialog
      title={title}
      onClose={onClose}
      actions={
        <>
          <Button autofocus onClick={onClose}>
            {t('Cancelar')}
          </Button>
          <Button
            kind="danger"
            onClick={() => {
              onClose()
              onYes()
            }}
          >
            {yes}
          </Button>
        </>
      }
    >
      {children}
    </Dialog>
  )
}

/** A panel that opens from a button and closes with Esc or by pressing outside. */
export function Popover({
  onClose,
  label,
  class: cls,
  children,
}: {
  onClose: () => void
  label: string
  class?: string
  children: ComponentChildren
}) {
  const ref = useRef<HTMLDivElement>(null)
  useLayer(onClose)
  useEffect(() => {
    const outside = (event: PointerEvent) => {
      const at = event.target as Node
      // The opener toggles by itself.
      if (!ref.current?.contains(at) && !ref.current?.parentElement?.contains(at)) onClose()
    }
    addEventListener('pointerdown', outside, true)
    return () => removeEventListener('pointerdown', outside, true)
  }, [onClose])
  useLayoutEffect(() => {
    const panel = ref.current
    const opener = document.activeElement as HTMLElement | null
    return () => {
      if (panel?.contains(document.activeElement)) opener?.focus()
    }
  }, [])
  return (
    <div ref={ref} role="dialog" aria-label={label} class={cx('cut edge absolute z-20 bg-plate', cls)}>
      {children}
    </div>
  )
}
