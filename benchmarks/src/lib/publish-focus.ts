import readmeReference from '../../references/v1.2.0-readme.json' with { type: 'json' }
import s13Readme from '../../references/v1.2.1-s13-readme.json' with { type: 'json' }
import type { RunRecord, LibraryInfo } from '../measure/Types/result.ts'
import { formatBytes, formatMs, formatRate, known } from './format.ts'
import type { ReleaseComparison } from './release-comparison.ts'

export const referenceIds = ['pdfmake', 'react-pdf'] as const
export const referenceVersions = (libraries: readonly LibraryInfo[]): string =>
    libraries
        .map(
            ({ id, version }) =>
                `${id === 'pdfmake' ? 'pdfmake' : 'React-PDF'} ${version}`,
        )
        .join(' and ')

export const publishedReadmeReferences = (repository: string) => ({
    versions: `pdfmake ${readmeReference.pdfmakeVersion} and React-PDF ${readmeReference.reactPdfVersion}`,
    nodeVersion: readmeReference.nodeVersion,
    rows: readmeReference.rows,
    link: `[Reference measurements](${repository}/actions/runs/${readmeReference.previousRun})`,
})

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

export const s13FocusValue = (p99Ms: number, pdfsPerSecond: number) => ({
    primary: p99Ms,
    text: `${formatMs(p99Ms)} at ${formatRate(pdfsPerSecond)} PDFs/s`,
})

export const focusValue = (record: RunRecord) => {
    if (record.scenario === 's8') {
        const batches = record.mass?.filter(
            ({ documents, workers }) => documents === 10_000 && workers === 4,
        )
        const batch = batches?.[0]
        if (
            batches?.length === 1 &&
            batch &&
            known(batch.docsPerSecond) &&
            known(batch.maxRssBytes)
        ) {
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
            return s13FocusValue(server.drift.p99Ms, server.pdfsPerSecond)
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
