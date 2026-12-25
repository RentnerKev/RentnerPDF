import { monitorEventLoopDelay } from 'node:perf_hooks'
import { latencySummary } from '../lib/stats.ts'
import { cpuMsSince, maxRssBytes } from './setup.ts'
import type { LatencySummary, ServerMeasurement } from './Types/result.types.ts'

/** The interval of the drift probe's timer chain, in ms. */
const tickMs = 1

/**
 * Event-loop delay of the S13 server. The timer-drift probe runs the same
 * code in every runtime: a chain of 1 ms timers records how late each one
 * fires. Node.js also gets `monitorEventLoopDelay` (1 ms resolution); Bun
 * implements it too, but its numbers are not verified against Node's, so
 * the drift probe is the metric that compares runtimes.
 */
export function eventLoopMonitor(server: ServerMeasurement['server']) {
    let drift: number[] = []
    let expected = performance.now() + tickMs
    function tick(): void {
        const now = performance.now()
        drift.push(Math.max(0, now - expected))
        expected = now + tickMs
        setTimeout(tick, tickMs)
    }
    setTimeout(tick, tickMs)
    const histogram =
        typeof Bun === 'undefined'
            ? monitorEventLoopDelay({ resolution: tickMs })
            : undefined
    histogram?.enable()
    let cpu = process.cpuUsage()

    function histogramSummary(): LatencySummary | undefined {
        return histogram === undefined
            ? undefined
            : {
                  samples: histogram.count,
                  p50Ms: histogram.percentile(50) / 1e6,
                  p99Ms: histogram.percentile(99) / 1e6,
                  maxMs: histogram.max / 1e6,
                  meanMs: histogram.mean / 1e6,
              }
    }

    return {
        /** Starts the measurement window. */
        reset: (): void => {
            drift = []
            histogram?.reset()
            cpu = process.cpuUsage()
        },
        /** The window so far. */
        result: (): ServerMeasurement => {
            const eventLoopDelay = histogramSummary()
            return {
                server,
                drift: latencySummary(drift),
                ...(eventLoopDelay === undefined ? {} : { eventLoopDelay }),
                cpuMs: cpuMsSince(cpu),
                maxRssBytes: maxRssBytes(),
            }
        },
    }
}
