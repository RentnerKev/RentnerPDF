import { table } from './format.ts'
import {
    focusAreas,
    focusValue,
    referenceIds,
    referenceVersions,
} from './publish-focus.ts'
import { releaseLinks } from './publish.ts'
import type { ReleaseComparison } from './release-comparison.ts'

export const performanceSection = (
    comparison: ReleaseComparison,
    options: { repository: string; report: string },
): string => {
    const references = comparison.groups.flatMap(
        (group) => group.comparison?.records ?? [],
    )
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
        const values = referenceIds.map((library) => {
            const row = references.find(
                (record) =>
                    record.scenario === id && record.library === library,
            )
            if (!row)
                throw new Error(
                    `Missing README reference measurement for ${id}/${library}`,
                )
            return row.unsupported ? 'Not supported' : focusValue(row).text
        })
        return [
            name,
            before.text,
            after.text,
            change === undefined
                ? '–'
                : `${change > 0 ? '+' : ''}${change.toFixed(1)}%`,
        ].concat(values)
    })
    return [
        '## Performance',
        '',
        `The native RentnerPDF results and the measurements for ${referenceVersions(comparison.referenceLibraries)} use the same runner and Node.js version for each focus area. Change compares the RentnerPDF releases on invoice throughput, timer drift p99 and the warm median for the two documents. Memory figures show peak RSS. ${releaseLinks(comparison, options.repository)}`,
        '',
        table(
            [
                'Focus area',
                `RentnerPDF v${comparison.baseline.version}`,
                `RentnerPDF v${comparison.candidate.version}`,
                'Change',
                'pdfmake',
                'React-PDF',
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
