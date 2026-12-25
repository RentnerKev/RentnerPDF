import type { RunRecord } from '../measure/Types/result.types.ts'

// Results read back from JSON hold `null` where a number was NaN.
export function known(value: number | null | undefined): value is number {
    return typeof value === 'number' && Number.isFinite(value)
}

export function formatMs(value: number | null | undefined): string {
    if (!known(value)) return '–'
    return `${value.toFixed(value < 10 ? 2 : 1)} ms`
}

export function formatBytes(value: number | null | undefined): string {
    if (!known(value)) return '–'
    if (value < 1024) return `${value} B`
    if (value < 1024 ** 2) return `${(value / 1024).toFixed(1)} KiB`
    if (value < 1024 ** 3) return `${(value / 1024 ** 2).toFixed(1)} MiB`
    return `${(value / 1024 ** 3).toFixed(2)} GiB`
}

export function formatRate(value: number | null | undefined): string {
    return known(value) ? value.toFixed(value < 10 ? 2 : 1) : '–'
}

/** `value / base` as `1.23×`. */
export function formatRatio(
    value: number | null | undefined,
    base: number | null | undefined,
): string {
    return known(value) && known(base) && base !== 0
        ? `${(value / base).toFixed(2)}×`
        : '–'
}

export function table(
    header: readonly string[],
    rows: readonly (readonly string[])[],
): string {
    return [
        `| ${header.join(' | ')} |`,
        `| ${header.map(() => '---').join(' | ')} |`,
        ...rows.map((row) => `| ${row.join(' | ')} |`),
    ].join('\n')
}

export function gateLabel(record: RunRecord): string {
    if (record.unsupported) return 'not supported'
    if (record.error) return 'error'
    if (!record.gate) return '–'
    return record.gate.passed ? 'pass' : 'FAIL'
}
