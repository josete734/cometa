import { useEffect, useMemo, useState } from 'preact/hooks'

/** A failed request can be retried. Never display a reply for a previous flight. */
export function useJson<T>(address: string | null | undefined) {
  const [attempt, setAttempt] = useState(0)
  const request = useMemo(() => ({ address, attempt }), [address, attempt])
  const [result, setResult] = useState<{ request: typeof request; value?: T }>()
  useEffect(() => {
    if (!request.address) return
    const controller = new AbortController()
    const timeout = setTimeout(() => {
      controller.abort()
      setResult({ request })
    }, 15000)
    fetch(request.address, { signal: controller.signal })
      .then((reply) => (reply.ok ? reply.json() : undefined))
      .then((value) => {
        if (!controller.signal.aborted) setResult({ request, value: value ?? undefined })
      })
      .catch(() => {
        if (!controller.signal.aborted) setResult({ request })
      })
      .finally(() => clearTimeout(timeout))
    return () => {
      clearTimeout(timeout)
      controller.abort()
    }
  }, [request])
  const ready = result?.request === request
  return {
    value: ready ? result.value : undefined,
    failed: ready && result.value === undefined,
    retry: () => setAttempt((n) => n + 1),
  }
}
