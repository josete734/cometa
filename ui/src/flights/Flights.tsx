import { ask, useSlice } from '../bridge/client'
import { Button } from '../kit/controls'
import { Icon } from '../kit/Icon'
import { Page } from '../kit/layout'
import { useLayer } from '../kit/overlay'
import { t } from '../lib/t'
import { List } from './List'
import { ReviewPage } from './Review'
import './types'

export default function FlightsPage() {
  const flights = useSlice('flights')
  if (!flights)
    return (
      <Page title={t('Vuelos')}>
        <Icon name="loader-circle" class="animate-spin text-paper-3" />
      </Page>
    )
  return flights.open ? <One /> : <List flights={flights} />
}

const close = () => ask('flights.close')

/** One flight, or why it cannot be shown. */
function One() {
  const review = useSlice('review')
  useLayer(close)
  if (review?.state === 'ready') return <ReviewPage key={review.data} review={review} />
  return (
    <Page
      title={t('Vuelos')}
      tools={
        <Button icon="arrow-left" onClick={close}>
          {t('Todos los vuelos')}
        </Button>
      }
    >
      {review?.state === 'failed' ? (
        <div role="alert" class="flex max-w-prose items-start gap-3 pt-6">
          <Icon name="triangle-alert" class="mt-0.5 shrink-0 text-amber" />
          <p class="font-medium">{review.message}</p>
        </div>
      ) : (
        <p role="status" class="flex items-center gap-3 pt-6 text-paper-2">
          <Icon name="loader-circle" class="animate-spin" />
          {t('Abriendo el vuelo…')}
        </p>
      )}
    </Page>
  )
}
