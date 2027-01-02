import { existsSync, readFileSync } from 'node:fs'
import publishedV133 from '../../references/v1.3.3-viewer.json' with { type: 'json' }
import publishedV140 from '../../references/v1.4.0-viewer.json' with { type: 'json' }
import { table } from './format.ts'
import { isRecord } from './record.ts'

const documents = {
    s2: '1-page invoice',
    s3: '100-page text report',
    s12: '500-page statement',
    's3-pdfmake': '100-page text report by pdfmake',
} as const
type DocumentId = keyof typeof documents
const viewers = ['rentner', 'iframe', 'react-pdf', 'pdfjs'] as const
type Viewer = (typeof viewers)[number]

interface Visit {
    /** The value of `link` in the samples. */
    readonly link?: string
    readonly suffix: string
    readonly ids: readonly DocumentId[]
    /** The viewer of Chromium has no engine that a page can preload. */
    readonly without?: Viewer
}
const everyDocument = ['s2', 's3', 's12', 's3-pdfmake'] as const
const visits: readonly Visit[] = [
    { link: 'local', suffix: '', ids: everyDocument },
    { link: 'network', suffix: ', 10 Mbit/s', ids: everyDocument },
    {
        link: 'preload',
        suffix: ', 10 Mbit/s, preload hint',
        ids: ['s2', 's12'],
        without: 'iframe',
    },
    {
        link: 'cached',
        suffix: ', 10 Mbit/s, second visit',
        ids: ['s2', 's12'],
    },
]
/** The README shows these documents for the first visit, over localhost. */
const readmeDocuments = ['s2', 's3', 's12'] as const
/** Runs before 1.3.3 measured over localhost only and did not name it. */
const localVisits: readonly Visit[] = [{ suffix: '', ids: readmeDocuments }]

const drawingViewers = ['rentner', 'pdfjs'] as const
const drawings = (['s3', 's12', 's3-pdfmake'] as const).flatMap((id) =>
    ([1, 2] as const).map((scale) => ({ id, scale })),
)
const rounds = 12

interface Timing {
    readonly median: number
    readonly p90: number
}

/** What a cell shows, for the row and the viewer it belongs to. */
type Cell = Readonly<Record<string, unknown>> & { readonly viewer: Viewer }

interface PublishedTiming extends Timing {
    readonly link?: string
    readonly scale?: number
    readonly id: string
    readonly viewer: string
}

/** The viewer figures a release published, by the commit of its tag. */
export interface PublishedViewers {
    readonly version: string
    readonly baselineCommit: string
    readonly run: string
    readonly browser: string
    readonly versions: Readonly<Record<string, string>>
    readonly firstPages: readonly PublishedTiming[]
    readonly drawing: readonly PublishedTiming[]
}

/** Add the figures of a release before publishing those of its successor. */
const publishedViewers: readonly PublishedViewers[] = [
    publishedV133,
    publishedV140,
]

// Each column uses the same documents, clock and sample count. The p90 is
// the nearest-rank percentile. Do not trim outliers or drop failed samples.
function timings(
    samples: unknown[],
    cell: Readonly<Record<string, unknown>>,
): Timing {
    const values: number[] = []
    for (let round = 0; round < rounds; round++) {
        const row = samples.find(
            (sample) =>
                isRecord(sample) &&
                sample.round === round &&
                Object.entries(cell).every(
                    ([name, value]) => sample[name] === value,
                ),
        )
        if (
            !isRecord(row) ||
            typeof row.ms !== 'number' ||
            !Number.isFinite(row.ms) ||
            row.ms <= 0
        )
            throw new Error(
                `Invalid viewer sample for ${JSON.stringify(cell)} in round ${round}`,
            )
        values.push(row.ms)
    }
    values.sort((a, b) => a - b)
    const median = (values[rounds / 2 - 1]! + values[rounds / 2]!) / 2
    const p90 = values[Math.ceil(rounds * 0.9) - 1]!
    return { median, p90 }
}

function text({ median, p90 }: Timing, format: (ms: number) => string) {
    return `${format(median)} / ${format(p90)} ms`
}

function publishedTiming(
    rows: readonly PublishedTiming[],
    cell: Readonly<Record<string, unknown>>,
): PublishedTiming {
    const row = rows.find((timing) =>
        Object.entries(cell).every(
            ([name, value]) => timing[name as keyof PublishedTiming] === value,
        ),
    )
    if (!row)
        throw new Error(
            `Missing published viewer figures for ${JSON.stringify(cell)}`,
        )
    return row
}

/** How the published run compares with this one, for the row of `cell`. */
function rowFactor(
    samples: unknown[],
    rows: readonly PublishedTiming[],
    cell: Cell,
): number {
    return (
        publishedTiming(rows, { ...cell, viewer: 'rentner' }).median /
        timings(samples, { ...cell, viewer: 'baseline' }).median
    )
}

/**
 * The figures of a cell on the run that the previous release published.
 * RentnerPDF gets its change against that release, measured in turns on one
 * runner. A viewer keeps its published figures while its version is the same.
 */
function projectedTimings(
    samples: unknown[],
    rows: readonly PublishedTiming[] | undefined,
    cell: Cell,
    isSameVersion: boolean,
): Timing {
    // Also checks the samples of a viewer that keeps its published figures.
    const { median, p90 } = timings(samples, cell)
    if (!rows) return { median, p90 }
    if (cell.viewer !== 'rentner' && isSameVersion)
        return publishedTiming(rows, cell)
    const factor = rowFactor(samples, rows, cell)
    return { median: median * factor, p90: p90 * factor }
}

/** The samples of `raw` without those of the previous release. */
function comparedSamples(raw: unknown): unknown[] {
    return Array.isArray(raw)
        ? raw.filter(
              (sample) => !isRecord(sample) || sample.viewer !== 'baseline',
          )
        : []
}

function whole(ms: number) {
    return String(Math.round(ms))
}
function tenths(ms: number) {
    return ms.toFixed(1)
}

function drawingTable(
    raw: unknown,
    pdfjs: string,
    published: PublishedViewers | undefined,
    isSameVersion: (viewer: Viewer) => boolean,
): string {
    const all =
        isRecord(raw) && Array.isArray(raw.samples)
            ? (raw.samples as unknown[])
            : []
    if (
        comparedSamples(all).length !==
        drawings.length * drawingViewers.length * rounds
    )
        throw new Error('Invalid viewer measurements of the drawing')
    return table(
        ['Drawing a page · median / p90', 'RentnerPDF', pdfjs],
        drawings.map(({ id, scale }) => {
            const row = [`${documents[id]}, ${scale * 100}%`]
            for (const viewer of drawingViewers)
                row.push(
                    text(
                        projectedTimings(
                            all,
                            published?.drawing,
                            { id, scale, viewer },
                            isSameVersion(viewer),
                        ),
                        tenths,
                    ),
                )
            return row
        }),
    )
}

/** The medians of a row on both runs, and the factor between them. */
function projectionRow(
    name: string,
    samples: unknown[],
    rows: readonly PublishedTiming[],
    cell: Readonly<Record<string, unknown>>,
    format: (ms: number) => string,
) {
    const own: Cell = { ...cell, viewer: 'rentner' }
    const factor = rowFactor(samples, rows, own)
    const { median } = timings(samples, own)
    return [
        name,
        `${format(publishedTiming(rows, own).median)} ms`,
        `${format(timings(samples, { ...cell, viewer: 'baseline' }).median)} ms`,
        `×${factor.toFixed(3)}`,
        `${format(median)} ms`,
        `${format(median * factor)} ms`,
    ]
}

/** What the runner of this run measured, next to the projected figures. */
function projectionTable(
    first: unknown[],
    drawing: unknown,
    published: PublishedViewers,
): string {
    const drawn =
        isRecord(drawing) && Array.isArray(drawing.samples)
            ? (drawing.samples as unknown[])
            : []
    return table(
        [
            'Median',
            `Published v${published.version}`,
            `Re-measured v${published.version}`,
            'Factor',
            'Measured candidate',
            'Projected candidate',
        ],
        [
            ...visits.flatMap(({ link, suffix, ids }) =>
                ids.map((id) =>
                    projectionRow(
                        documents[id] + suffix,
                        first,
                        published.firstPages,
                        { link, id },
                        whole,
                    ),
                ),
            ),
            ...drawings.map(({ id, scale }) =>
                projectionRow(
                    `Drawing: ${documents[id]}, ${scale * 100}%`,
                    drawn,
                    published.drawing,
                    { id, scale },
                    tenths,
                ),
            ),
        ],
    )
}

export interface ViewerSections {
    readonly readme: string
    readonly report: string
}

export function viewerSections(
    raw: unknown,
    commit: string,
    runUrl: string,
    repository: string,
    published?: PublishedViewers,
): ViewerSections | undefined {
    if (!isRecord(raw) || raw.commit !== commit) return undefined
    const { run, browser, versions } = raw
    const all = Array.isArray(raw.samples) ? (raw.samples as unknown[]) : []
    // The samples of the previous release only project this one onto its run.
    const samples = comparedSamples(all)
    const hasVisits = samples.some((sample) => isRecord(sample) && sample.link)
    const measured = hasVisits ? visits : localVisits
    const cells = measured.flatMap(({ ids, without }) =>
        ids.flatMap(() => viewers.filter((viewer) => viewer !== without)),
    )
    if (
        typeof run !== 'string' ||
        !/^\d+$/.test(run) ||
        runUrl !== `${repository}/actions/runs/${run}` ||
        typeof browser !== 'string' ||
        !/^\d+(\.\d+){3}$/.test(browser) ||
        !isRecord(versions) ||
        samples.length !== cells.length * rounds
    )
        throw new Error('Invalid viewer measurements or benchmark run')
    const installed = versions
    function version(name: string) {
        const value = installed[name]
        if (typeof value !== 'string' || !/^\d+\.\d+\.\d+$/.test(value))
            throw new Error(`Missing viewer version for ${name}`)
        return value
    }
    const pdfjs = `PDF.js ${version('pdfjs-dist')}`
    /** Whether the previous release published this version of a viewer. */
    function isSameVersion(viewer: Viewer) {
        const packages = { 'react-pdf': 'react-pdf', pdfjs: 'pdfjs-dist' }
        return (
            published?.browser === browser &&
            (viewer !== 'react-pdf' && viewer !== 'pdfjs'
                ? true
                : published?.versions[packages[viewer]] ===
                  installed[packages[viewer]])
        )
    }
    function firstPages(rows: readonly Visit[]) {
        return table(
            [
                'First visible page · median / p90',
                'RentnerPDF',
                'Chromium iframe',
                `React-PDF ${version('react-pdf')}`,
                pdfjs,
            ],
            rows.flatMap(({ link, suffix, ids, without }) =>
                ids.map((id) => {
                    const row = [documents[id] + suffix]
                    for (const viewer of viewers)
                        row.push(
                            viewer === without
                                ? '–'
                                : text(
                                      projectedTimings(
                                          all,
                                          published?.firstPages,
                                          { link, id, viewer },
                                          isSameVersion(viewer),
                                      ),
                                      whole,
                                  ),
                        )
                    return row
                }),
            ),
        )
    }
    const method = `Chromium ${browser.split('.')[0]} · ${rounds} fresh browser contexts per cell · Includes viewer startup and PDF transfer`
    const readme = [
        '### PDF viewers',
        '',
        firstPages([{ ...measured[0]!, ids: readmeDocuments }]),
        '',
        `${method} over localhost.${published ? ` RentnerPDF is [projected](docs/benchmarks.md#viewer-projection) onto the published v${published.version} run, and the other viewers keep their figures from it while their versions are the same.` : ''}`,
    ].join('\n')
    const report = [
        '## PDF viewers',
        '',
        firstPages(measured),
        '',
        `${method}${hasVisits ? ', over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF' : ' over localhost'}.`,
        ...(hasVisits
            ? [
                  '',
                  drawingTable(raw.drawing, pdfjs, published, isSameVersion),
                  '',
                  'Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.',
              ]
            : []),
        ...(published
            ? [
                  '',
                  '### Viewer projection',
                  '',
                  `The tables above keep the published v${published.version} run, so that the speed of a runner does not look like a change. Both releases of RentnerPDF opened and drew every PDF in turns on one runner. Each figure of RentnerPDF is multiplied by the ratio between the published and the re-measured v${published.version} median of its row. Chromium, React-PDF and PDF.js keep their [published v${published.version} figures](${repository}/actions/runs/${published.run}) while their versions are the same; otherwise the factor of the row applies to them as well. The viewer samples hold what this run measured for all of them.`,
                  '',
                  projectionTable(all, raw.drawing, published),
              ]
            : []),
        '',
        '[Viewer samples](../benchmarks/references/viewer.json)',
    ].join('\n')
    return { readme, report }
}

export function publishedViewer(
    commit: string,
    runUrl: string,
    repository: string,
    baselineCommit: string,
) {
    const source = new URL('../../references/viewer.json', import.meta.url)
    if (!existsSync(source)) return undefined
    return viewerSections(
        JSON.parse(readFileSync(source, 'utf8')),
        commit,
        runUrl,
        repository,
        publishedViewers.find(
            (published) => published.baselineCommit === baselineCommit,
        ),
    )
}
