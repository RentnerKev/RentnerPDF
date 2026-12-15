import { table } from './format.ts'
import {
    archivedReadmeReference,
    focusAreas,
    focusValue,
    publishedReadmeReferences,
    publishedRunnerProjection,
    referenceIds,
    referenceVersions,
    s13FocusValue,
    s13ReadmeProjection,
} from './publish-focus.ts'
import { releaseLinks } from './publish.ts'
import { publishedViewer } from './publish-viewer.ts'
import type { ReleaseComparison } from './release-comparison.ts'

export const performanceSection = (
    comparison: ReleaseComparison,
    options: { repository: string; report: string },
): string => {
    const published =
        comparison.mode === 'published'
            ? publishedReadmeReferences(options.repository)
            : undefined
    const archived = published
        ? undefined
        : archivedReadmeReference(
              comparison.runUrl,
              comparison.candidate.commit,
              options.repository,
          )
    const references = comparison.groups.flatMap(
        (group) => group.comparison?.records ?? [],
    )
    const projection = s13ReadmeProjection(comparison, options.repository)
    const runner = archived
        ? undefined
        : publishedRunnerProjection(comparison, options.repository)
    const history = published && comparison.history
    const viewer =
        comparison.runUrl && !archived
            ? publishedViewer(
                  comparison.candidate.commit,
                  comparison.runUrl,
                  options.repository,
              )
            : undefined
    const rows = focusAreas.map(([id, name]) => {
        const pair = comparison.records.find(
            ({ baseline }) =>
                baseline.scenario === id &&
                baseline.library === 'rentnerpdf' &&
                baseline.runtime === 'node',
        )
        if (!pair) throw new Error(`Missing README focus measurement for ${id}`)
        const old = archived?.rows[id]
        const earlier = history?.records.find(
            (row) =>
                row.scenario === id &&
                row.library === 'rentnerpdf' &&
                row.runtime === 'node',
        )
        if (history && !earlier)
            throw new Error(`Missing historical README measurement for ${id}`)
        const value = runner?.scale(id, pair.baseline).value ?? focusValue
        const before = old?.rentnerpdf ?? value(pair.baseline)
        const after =
            id === 's13' && projection
                ? s13FocusValue(
                      before.primary * projection.timerDriftRatio,
                      projection.estimatedThroughput,
                  )
                : value(pair.candidate)
        const values =
            old?.references ??
            published?.rows[id].references ??
            referenceIds.map((library) => {
                const row = references.find(
                    (record) =>
                        record.scenario === id && record.library === library,
                )
                if (!row)
                    throw new Error(
                        `Missing README reference measurement for ${id}/${library}`,
                    )
                return row.unsupported ? 'Not supported' : value(row).text
            })
        const change =
            before.primary === 0
                ? undefined
                : (after.primary / before.primary - 1) * 100
        return [
            name,
            ...(earlier ? [focusValue(earlier).text] : []),
            before.text,
            after.text,
            change === undefined
                ? '–'
                : `${change > 0 ? '+' : ''}${change.toFixed(1)}%`,
        ].concat(values)
    })
    const comparisonSource = published
        ? projection
            ? `The v${comparison.candidate.version} HTTP server values are projected for the v${comparison.baseline.version} runner.`
            : undefined
        : archived
          ? `The previous README reports native RentnerPDF (${archived.engineCommit.slice(0, 7)}), pdfmake ${archived.pdfmakeVersion} and React-PDF ${archived.reactPdfVersion} from December 6 on Node.js ${archived.nodeVersion}. RentnerPDF v${comparison.candidate.version} comes from the December 8 run on Node.js ${comparison.groups[0]?.candidate.environment.runtimes.node}. Both runs used four-vCPU GitHub-hosted Linux runners. Change compares invoice throughput, timer drift p99 and warm document timings across the two runs. Memory figures show peak RSS. ${archived.links}`
          : runner
            ? `RentnerPDF v${comparison.baseline.version}, v${comparison.candidate.version}, ${referenceVersions(comparison.referenceLibraries)} ran on the same runner and Node.js version for each focus area. The table projects these results onto the published v${comparison.baseline.version} run: every figure is multiplied by the ratio between the published and the re-measured v${comparison.baseline.version} figure of its focus area, so v${comparison.baseline.version} shows its published values. Change compares the RentnerPDF releases on the same runner. Memory figures show peak RSS. ${releaseLinks(comparison, options.repository)} · ${runner.link}`
            : `The native RentnerPDF results and the measurements for ${referenceVersions(comparison.referenceLibraries)} use the same runner and Node.js version for each focus area. Change compares the RentnerPDF releases on invoice throughput, timer drift p99 and the warm median for the two documents. Memory figures show peak RSS. ${releaseLinks(comparison, options.repository)}`
    return [
        '## Performance',
        '',
        ...(comparisonSource ? [comparisonSource, ''] : []),
        table(
            [
                'Focus area',
                ...(history ? [`RentnerPDF v${history.version}`] : []),
                archived
                    ? 'RentnerPDF (previous README)'
                    : `RentnerPDF v${comparison.baseline.version}`,
                `RentnerPDF v${comparison.candidate.version}`,
                history
                    ? `Change vs v${comparison.baseline.version}`
                    : archived || published
                      ? 'Change across runs'
                      : 'Change',
                'pdfmake',
                'React-PDF',
            ],
            rows,
        ),
        '',
        ...(viewer ? [viewer, ''] : []),
        [
            `[Generation results](${options.report})`,
            ...(viewer
                ? ['[Viewer samples](benchmarks/references/viewer.json)']
                : []),
            ...(published && comparison.runUrl
                ? [`[CI run](${comparison.runUrl})`]
                : []),
        ].join(' · '),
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
