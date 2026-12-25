import type { MassPoint } from '../measure/Types/result.types.ts'
import { formatMs, formatRatio, known } from './format.ts'

// The S8 e-invoice batches next to the plain batches of the same run, for
// the local and the published report.

/** The batches of plain invoices, without the e-invoice batches. */
export function plainBatches(points: readonly MassPoint[]): MassPoint[] {
    return points.filter(({ eInvoice }) => eInvoice !== true)
}

export function eInvoiceBatches(points: readonly MassPoint[]): MassPoint[] {
    return points.filter(({ eInvoice }) => eInvoice === true)
}

/** The plain batch with the invoices, workers and parallelism of `point`. */
export function plainCounterpart(
    point: MassPoint,
    points: readonly MassPoint[],
): MassPoint | undefined {
    return plainBatches(points).find(
        (plain) =>
            plain.documents === point.documents &&
            plain.workers === point.workers &&
            plain.parallelism === point.parallelism,
    )
}

/** CPU time per invoice over the plain batch, as `+0.42 ms (+20 %)`. */
export function extraCpu(
    point: MassPoint,
    plain: MassPoint | undefined,
): string {
    const base = plain?.cpuMsPerDocument
    if (!known(base) || base === 0 || !known(point.cpuMsPerDocument)) return '–'
    const extra = point.cpuMsPerDocument - base
    const sign = extra < 0 ? '-' : '+'
    return `${sign}${formatMs(Math.abs(extra))} (${sign}${Math.round(Math.abs(extra / base) * 100)} %)`
}

/** Docs/s over the plain batch, as `0.80×`. */
export function plainRatio(
    point: MassPoint,
    plain: MassPoint | undefined,
): string {
    return formatRatio(point.docsPerSecond, plain?.docsPerSecond)
}
