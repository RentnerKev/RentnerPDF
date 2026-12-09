import { looksLikePdf } from './invoice-batch.ts'

// The S13 load generator: closed-loop `/invoice` requests and a `/health`
// probe against the server child, from the orchestrator's own process.

export interface LoadOutcome {
    /** Complete PDFs received. */
    readonly pdfs: number
    /** Failed requests, error statuses and incomplete PDFs. */
    readonly failures: number
    readonly wallMs: number
    /** Request to complete response, per `/invoice` request. */
    readonly latencies: readonly number[]
    readonly first?: Uint8Array
}

/**
 * Keeps `concurrency` `/invoice` requests in flight until `durationMs` has
 * passed; requests in flight at the deadline still complete and count.
 */
export const invoiceLoad = async (
    base: string,
    concurrency: number,
    durationMs: number,
): Promise<LoadOutcome> => {
    const start = performance.now()
    const deadline = start + durationMs
    const latencies: number[] = []
    let pdfs = 0
    let failures = 0
    let first: Uint8Array | undefined
    const lane = async (): Promise<void> => {
        while (performance.now() < deadline) {
            const sent = performance.now()
            try {
                // oxlint-disable-next-line no-await-in-loop -- one request in flight per lane
                const response = await fetch(`${base}/invoice`)
                // oxlint-disable-next-line no-await-in-loop -- see above
                const bytes = new Uint8Array(await response.arrayBuffer())
                latencies.push(performance.now() - sent)
                if (response.ok && looksLikePdf(bytes)) {
                    pdfs += 1
                    first ??= bytes
                } else {
                    failures += 1
                }
            } catch {
                failures += 1
            }
        }
    }
    await Promise.all(Array.from({ length: concurrency }, lane))
    return {
        pdfs,
        failures,
        wallMs: performance.now() - start,
        latencies,
        ...(first === undefined ? {} : { first }),
    }
}

const pause = async (ms: number): Promise<void> =>
    new Promise((resolve) => {
        setTimeout(resolve, ms)
    })

/**
 * Calls `/health` one request at a time, `intervalMs` apart, while
 * `active()` holds; returns the latencies.
 */
export const healthProbe = async (
    base: string,
    intervalMs: number,
    active: () => boolean,
): Promise<number[]> => {
    const latencies: number[] = []
    while (active()) {
        const sent = performance.now()
        // oxlint-disable-next-line no-await-in-loop -- the probe is sequential by design
        const response = await fetch(`${base}/health`)
        // oxlint-disable-next-line no-await-in-loop -- see above
        await response.text()
        latencies.push(performance.now() - sent)
        // oxlint-disable-next-line no-await-in-loop -- see above
        await pause(intervalMs)
    }
    return latencies
}

/**
 * `durationMs` of `invoiceLoad` with `healthProbe` alongside; rejects with
 * the probe's error once the load has ended.
 */
export const probedLoad = async (
    base: string,
    concurrency: number,
    durationMs: number,
    probeIntervalMs: number,
): Promise<{ readonly load: LoadOutcome; readonly health: number[] }> => {
    let loading = true
    const probe = healthProbe(base, probeIntervalMs, () => loading)
    // The probe fails at once when the server dies (a crash, an OOM kill)
    // or resets a connection, while the load runs on to its deadline. Bun
    // ends the orchestrator on an unhandled rejection, so the probe gets a
    // handler now; `await probe` below still rethrows its error.
    probe.catch(() => undefined)
    const load = await invoiceLoad(base, concurrency, durationMs)
    loading = false
    return { load, health: await probe }
}
