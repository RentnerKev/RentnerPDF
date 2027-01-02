import readmeReference from '../../references/v1.2.0-readme.json' with { type: 'json' }
import s13Readme from '../../references/v1.2.1-s13-readme.json' with { type: 'json' }
import publishedV121 from '../../references/v1.2.1-readme.json' with { type: 'json' }
import publishedV130 from '../../references/v1.3.0-readme.json' with { type: 'json' }
import publishedV131 from '../../references/v1.3.1-readme.json' with { type: 'json' }
import publishedV132 from '../../references/v1.3.2-readme.json' with { type: 'json' }
import publishedV133 from '../../references/v1.3.3-readme.json' with { type: 'json' }
import publishedV140 from '../../references/v1.4.0-readme.json' with { type: 'json' }
import type { RunRecord, LibraryInfo } from '../measure/Types/result.types.ts'
import { formatBytes, formatMs, formatRate, known } from './format.ts'
import type { ReleaseComparison } from './release-comparison.ts'

export const referenceIds = ['pdfmake', 'react-pdf'] as const
export function referenceVersions(libraries: readonly LibraryInfo[]): string {
    return libraries
        .map(
            ({ id, version }) =>
                `${id === 'pdfmake' ? 'pdfmake' : 'React-PDF'} ${version}`,
        )
        .join(' and ')
}

export function publishedReadmeReferences(repository: string) {
    return {
        versions: `pdfmake ${readmeReference.pdfmakeVersion} and React-PDF ${readmeReference.reactPdfVersion}`,
        nodeVersion: readmeReference.nodeVersion,
        rows: readmeReference.rows,
        link: `[Reference measurements](${repository}/actions/runs/${readmeReference.previousRun})`,
    }
}

export function s13ReadmeProjection(
    comparison: ReleaseComparison,
    repository: string,
) {
    if (
        comparison.mode !== 'published' ||
        comparison.baseline.commit !== s13Readme.baselineCommit ||
        comparison.candidate.commit !== s13Readme.candidateCommit ||
        comparison.runUrl !==
            `${repository}/actions/runs/${s13Readme.candidateRun}`
    ) {
        return undefined
    }
    return s13Readme
}

/** Use the published snapshot only with the selected v1.2.0 measurement run. */
export function archivedReadmeReference(
    runUrl: string | undefined,
    candidateCommit: string,
    repository: string,
) {
    if (
        runUrl !==
            `${repository}/actions/runs/${readmeReference.candidateRun}` ||
        candidateCommit !== readmeReference.candidateCommit
    )
        return undefined
    return {
        ...readmeReference,
        links: `[Previous README](${repository}/blob/${readmeReference.readmeCommit}/README.md#performance) · [December 6 measurements](${repository}/actions/runs/${readmeReference.previousRun}) · [December 8 measurements](${runUrl})`,
    }
}

export const focusAreas = [
    ['s8', '10,000 invoices, 4 concurrent renders'],
    ['s13', 'HTTP invoice server, timer drift p99'],
    ['s12', '500-page statement, 24,000 rows with running totals'],
    ['s3', '100-page text report'],
] as const

type FocusId = (typeof focusAreas)[number][0]

export function s13FocusValue(p99Ms: number, pdfsPerSecond: number) {
    return {
        primary: p99Ms,
        text: `${formatMs(p99Ms)} at ${formatRate(pdfsPerSecond)} PDFs/s`,
    }
}

function focusText(
    scenario: string,
    primary: number,
    secondary: number,
): string {
    return scenario === 's8'
        ? `${formatRate(primary)} docs/s, ${formatBytes(secondary)}`
        : scenario === 's13'
          ? s13FocusValue(primary, secondary).text
          : `${formatMs(primary)}, ${formatBytes(secondary)}`
}

/**
 * The compared figure of a focus area and its second figure: peak RSS, or
 * throughput for the HTTP server.
 */
function focusFigures(record: RunRecord): readonly [number, number] {
    if (record.scenario === 's8') {
        const batches = record.mass?.filter(
            ({ documents, workers, eInvoice }) =>
                documents === 10_000 && workers === 4 && eInvoice !== true,
        )
        const batch = batches?.[0]
        if (
            batches?.length === 1 &&
            batch &&
            known(batch.docsPerSecond) &&
            known(batch.maxRssBytes)
        ) {
            return [batch.docsPerSecond, batch.maxRssBytes]
        }
    } else if (record.scenario === 's13') {
        const server = record.server
        if (
            server &&
            known(server.drift.p99Ms) &&
            known(server.pdfsPerSecond)
        ) {
            return [server.drift.p99Ms, server.pdfsPerSecond]
        }
    } else {
        const warm = record.warm
        if (
            warm &&
            known(warm.warm.medianMs) &&
            known(warm.memory.maxRssBytes)
        ) {
            return [warm.warm.medianMs, warm.memory.maxRssBytes]
        }
    }
    throw new Error(`Missing README focus measurement for ${record.scenario}`)
}

export function focusValue(record: RunRecord) {
    const [primary, secondary] = focusFigures(record)
    return { primary, text: focusText(record.scenario, primary, secondary) }
}

/**
 * The README figures a release published, by the commit that a later run
 * measures as its baseline. `readmeCommit` names the README that shows them
 * where the release tag's README does not.
 */
interface PublishedRun {
    readonly baselineCommit: string
    readonly readmeCommit?: string
    readonly note: string
    readonly rows: Readonly<
        Record<
            FocusId,
            { readonly primary: number; readonly secondary: number }
        >
    >
}

/** The published README figures of each release since paired runs began. */
const publishedRuns: readonly PublishedRun[] = [
    publishedV121,
    publishedV130,
    publishedV131,
    publishedV132,
    publishedV133,
    publishedV140,
]

/**
 * Projects paired results onto the published run of the baseline release,
 * so the README keeps its published values. Every figure of a focus area is
 * multiplied by the ratio between the published and the re-measured baseline
 * figure. The change between releases stays the same-runner change.
 */
export function publishedRunnerProjection(
    comparison: ReleaseComparison,
    repository: string,
) {
    const reference = publishedRuns.find(
        ({ baselineCommit }) => baselineCommit === comparison.baseline.commit,
    )
    if (comparison.mode !== 'paired' || !reference) return undefined
    return {
        link: `[Published v${comparison.baseline.version} results](${repository}/blob/${reference.readmeCommit ?? reference.baselineCommit}/README.md#performance)`,
        note: reference.note,
        scale: (id: FocusId, baseline: RunRecord) => {
            const published = reference.rows[id]
            const [primary, secondary] = focusFigures(baseline)
            const factors = [
                published.primary / primary,
                published.secondary / secondary,
            ] as const
            return {
                factors,
                value: (record: RunRecord) => {
                    const [value, second] = focusFigures(record)
                    const projected = value * factors[0]
                    return {
                        primary: projected,
                        text: focusText(id, projected, second * factors[1]),
                    }
                },
            }
        },
    }
}
