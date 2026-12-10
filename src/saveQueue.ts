// One writer per independent document. Compare serialized snapshots, including
// edits made while an earlier request is in flight (even a revert to baseline).
export function makeWriter(
  read: () => string,
  write: (json: string) => Promise<void>,
  status: (pending: boolean, error: string) => void,
  delay = 150,
) {
  let committed = '',
    running: Promise<void> | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  const stop = () => {
    clearTimeout(timer)
    timer = undefined
  }
  async function drain() {
    while (true) {
      const next = read()
      if (next === committed) return
      await write(next)
      committed = next
    }
  }
  async function flush(): Promise<void> {
    stop()
    if (!running) {
      status(true, '')
      running = drain().finally(() => {
        running = undefined
      })
    }
    try {
      await running
      if (read() !== committed) return flush()
      status(false, '')
    } catch (e) {
      status(false, String(e))
      throw e
    }
  }
  return {
    baseline() {
      stop()
      committed = read()
      status(false, '')
    },
    changed() {
      stop()
      status(true, '')
      timer = setTimeout(() => {
        void flush().catch(() => {})
      }, delay)
    },
    flush,
  }
}

export function delayValue(raw: string): number | null {
  const n = Number(raw)
  return raw.trim() !== '' && Number.isSafeInteger(n) && n >= 0 && n <= 3600000 ? n : null
}
