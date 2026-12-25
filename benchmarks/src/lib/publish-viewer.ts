import { existsSync, readFileSync } from 'node:fs'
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

// Each column uses the same documents, clock and sample count. The p90 is
// the nearest-rank percentile. Do not trim outliers or drop failed samples.
function timings(
    samples: unknown[],
    cell: Readonly<Record<string, unknown>>,
    format: (ms: number) => string,
): string {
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
    return `${format(median)} / ${format(p90)} ms`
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

function drawingTable(raw: unknown, pdfjs: string): string {
    const samples = comparedSamples(isRecord(raw) ? raw.samples : undefined)
    if (samples.length !== drawings.length * drawingViewers.length * rounds)
        throw new Error('Invalid viewer measurements of the drawing')
    return table(
        ['Drawing a page · median / p90', 'RentnerPDF', pdfjs],
        drawings.map(({ id, scale }) => {
            const row = [`${documents[id]}, ${scale * 100}%`]
            for (const viewer of drawingViewers)
                row.push(timings(samples, { id, scale, viewer }, tenths))
            return row
        }),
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
): ViewerSections | undefined {
    if (!isRecord(raw) || raw.commit !== commit) return undefined
    const { run, browser, versions } = raw
    // The table compares viewers. The samples of the previous release stay in the file.
    const samples = comparedSamples(raw.samples)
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
                                : timings(samples, { link, id, viewer }, whole),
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
        `${method} over localhost.`,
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
                  drawingTable(raw.drawing, pdfjs),
                  '',
                  'Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.',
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
) {
    const source = new URL('../../references/viewer.json', import.meta.url)
    if (!existsSync(source)) return undefined
    return viewerSections(
        JSON.parse(readFileSync(source, 'utf8')),
        commit,
        runUrl,
        repository,
    )
}
