import type { RunRecord } from '../measure/Types/result.ts'
import { formatBytes, formatMs, formatRate, known, table } from './format.ts'
import { releaseLinks } from './publish.ts'
import type { ReleaseComparison } from './release-comparison.ts'

const focusAreas = [
    ['s8', '10,000 invoices, 4 concurrent renders'],
    ['s13', 'HTTP invoice server, timer drift p99'],
    ['s12', '500-page statement, 24,000 rows with running totals'],
    ['s3', '100-page text report'],
] as const

const focusValue = (record: RunRecord) => {
    if (record.scenario === 's8') {
        const batch = record.mass?.find(
            ({ documents, workers }) => documents === 10_000 && workers === 4,
        )
        if (batch && known(batch.docsPerSecond) && known(batch.maxRssBytes)) {
            return {
                primary: batch.docsPerSecond,
                text: `${formatRate(batch.docsPerSecond)} docs/s, ${formatBytes(batch.maxRssBytes)}`,
            }
        }
    } else if (record.scenario === 's13') {
        const server = record.server
        if (
            server &&
            known(server.drift.p99Ms) &&
            known(server.pdfsPerSecond)
        ) {
            return {
                primary: server.drift.p99Ms,
                text: `${formatMs(server.drift.p99Ms)} at ${formatRate(server.pdfsPerSecond)} PDFs/s`,
            }
        }
    } else {
        const warm = record.warm
        if (
            warm &&
            known(warm.warm.medianMs) &&
            known(warm.memory.maxRssBytes)
        ) {
            return {
                primary: warm.warm.medianMs,
                text: `${formatMs(warm.warm.medianMs)}, ${formatBytes(warm.memory.maxRssBytes)}`,
            }
        }
    }
    throw new Error(`Missing README focus measurement for ${record.scenario}`)
}

export const performanceSection = (
    comparison: ReleaseComparison,
    options: { repository: string; report: string },
): string => {
    const rows = focusAreas.map(([id, name]) => {
        const pair = comparison.records.find(
            ({ baseline }) =>
                baseline.scenario === id &&
                baseline.library === 'rentnerpdf' &&
                baseline.runtime === 'node',
        )
        if (!pair) throw new Error(`Missing README focus measurement for ${id}`)
        const before = focusValue(pair.baseline)
        const after = focusValue(pair.candidate)
        const change =
            before.primary === 0
                ? undefined
                : (after.primary / before.primary - 1) * 100
        return [
            name,
            before.text,
            after.text,
            change === undefined
                ? '–'
                : `${change > 0 ? '+' : ''}${change.toFixed(1)}%`,
        ]
    })
    return [
        '## Performance',
        '',
        `The native engine ran under Node.js on the same runner for each release pair. The change column compares invoice throughput, timer drift p99, and the warm median for the two documents. Memory figures show peak RSS. ${releaseLinks(comparison, options.repository)}`,
        '',
        table(
            [
                'Focus area',
                `v${comparison.baseline.version}`,
                `v${comparison.candidate.version}`,
                'Change',
            ],
            rows,
        ),
        '',
        `[All scenarios, native and WebAssembly results on Node.js and Bun, raw data and reproduction steps](${options.report})`,
    ].join('\n')
}

/** Replace the top-level README section while preserving surrounding bytes and line endings. */
export function replacePerformance(readme: string, section: string): string {
    let fence = ''
    const headings: { start: number; performance: boolean }[] = []
    for (const match of readme.matchAll(
        /^ {0,3}(?:(`{3,}|~{3,})([^\r\n]*)|(#{1,2})[ \t]+([^\r\n]+))/gm,
    )) {
        const marker = match[1]
        if (marker) {
            if (!fence) fence = marker
            else if (marker.startsWith(fence) && !match[2]?.trim()) fence = ''
        } else if (!fence) {
            headings.push({
                start: match.index,
                performance:
                    match[3] === '##' && match[4]?.trim() === 'Performance',
            })
        }
    }
    const index = headings.findIndex(({ performance }) => performance)
    const heading = headings[index]
    if (
        !heading ||
        headings.some(({ performance }, i) => performance && i > index)
    ) {
        throw new Error(
            'Expected exactly one ## Performance section in the README',
        )
    }
    const end = headings[index + 1]?.start ?? readme.length
    const newline = readme.slice(heading.start).match(/\r?\n/)?.[0] ?? '\n'
    const inserted = section.trimEnd().replaceAll(/\r?\n/g, newline)
    return (
        readme.slice(0, heading.start) +
        inserted +
        newline +
        (end < readme.length ? newline : '') +
        readme.slice(end)
    )
}
