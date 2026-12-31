import { ask, slice } from '../bridge/client'
import { Button } from '../kit/controls'
import { Note } from '../kit/layout'
import { t } from '../lib/t'

/** Shared by Start and the controller settings. Only the core can identify a silent Legion Go. */
export function PadWarning({ mute = false }: { mute?: boolean }) {
  const view = slice('view').value
  if (view.page !== 'connect' && !(view.page === 'settings' && view.at === 'pad')) return null
  const space =
    view.legion_space != null && slice('flight').value.source === 'none' ? view.legion_space : null
  if (space == null && !mute) return null
  return (
    <Note tone="danger" title={t('El mando no envía nada')}>
      {space == null
        ? t('Comprueba si Steam u otro programa está usando el mando.')
        : t(
            'Abre Lenovo Legion Space, vuelve a Cometa, suelta las palancas, los gatillos y los botones y vuelve a probar.',
          )}
      {space === true && (
        <Button class="mt-2 block!" onClick={() => ask('pad.legion_space')}>
          {t('Abrir Legion Space')}
        </Button>
      )}
    </Note>
  )
}
