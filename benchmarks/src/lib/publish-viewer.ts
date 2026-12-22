import { existsSync, readFileSync } from 'node:fs'
import { table } from './format.ts'
import { isRecord } from './record.ts'

const documents = [
    ['s2', '1-page invoice'],
    ['s3', '100-page text report'],
    ['s12', '500-page statement'],
] as const
const viewers = ['rentner', 'iframe', 'react-pdf', 'pdfjs'] as const
const links = [
    ['local', ''],
    ['network', ', 10 Mbit/s'],
] as const
/** Runs before 1.3.3 measured over localhost only and did not name it. */
const localLinks = [[undefined, '']] as const
const rounds = 12

// Each column uses the same documents, clock and sample count. The p90 is
// the nearest-rank percentile. Do not trim outliers or drop failed samples.
function timings(
    samples: unknown[],
    link: string | undefined,
    id: string,
    viewer: string,
): string {
    const values: number[] = []
    for (let round = 0; round < rounds; round++) {
        const row = samples.find(
            (sample) =>
                isRecord(sample) &&
                sample.link === link &&
                sample.id === id &&
                sample.viewer === viewer &&
                sample.round === round,
        )
        if (
            !isRecord(row) ||
            typeof row.ms !== 'number' ||
            !Number.isFinite(row.ms) ||
            row.ms <= 0
        )
            throw new Error(
                `Invalid viewer sample for ${link ?? 'local'}/${id}/${viewer}/${round}`,
            )
        values.push(row.ms)
    }
    values.sort((a, b) => a - b)
    const median = (values[rounds / 2 - 1]! + values[rounds / 2]!) / 2
    const p90 = values[Math.ceil(rounds * 0.9) - 1]!
    return `${Math.round(median)} / ${Math.round(p90)} ms`
}

export function viewerSection(
    raw: unknown,
    commit: string,
    runUrl: string,
    repository: string,
): string | undefined {
    if (!isRecord(raw) || raw.commit !== commit) return undefined
    const { run, browser, versions } = raw
    // The table compares viewers. The samples of the previous release stay in the file.
    const samples = Array.isArray(raw.samples)
        ? raw.samples.filter(
              (sample) => !isRecord(sample) || sample.viewer !== 'baseline',
          )
        : []
    const hasLinks = samples.some((sample) => isRecord(sample) && sample.link)
    const measured = hasLinks ? links : localLinks
    if (
        typeof run !== 'string' ||
        !/^\d+$/.test(run) ||
        runUrl !== `${repository}/actions/runs/${run}` ||
        typeof browser !== 'string' ||
        !/^\d+(\.\d+){3}$/.test(browser) ||
        !isRecord(versions) ||
        samples.length !==
            measured.length * documents.length * viewers.length * rounds
    )
        throw new Error('Invalid viewer measurements or benchmark run')
    const version = (name: string) => {
        const value = versions[name]
        if (typeof value !== 'string' || !/^\d+\.\d+\.\d+$/.test(value))
            throw new Error(`Missing viewer version for ${name}`)
        return value
    }
    return [
        '### PDF viewers',
        '',
        table(
            [
                'First visible page · median / p90',
                'RentnerPDF',
                'Chromium iframe',
                `React-PDF ${version('react-pdf')}`,
                `PDF.js ${version('pdfjs-dist')}`,
            ],
            measured.flatMap(([link, suffix]) =>
                documents.map(([id, name]) => {
                    const row: string[] = [name + suffix]
                    for (const viewer of viewers)
                        row.push(timings(samples, link, id, viewer))
                    return row
                }),
            ),
        ),
        '',
        `Chromium ${browser.split('.')[0]} · ${rounds} fresh browser contexts per cell · Includes viewer startup and PDF transfer${hasLinks ? ', over localhost or a simulated connection with 10 Mbit/s and 50 ms per request' : ' over localhost'}.`,
    ].join('\n')
}

export function publishedViewer(
    commit: string,
    runUrl: string,
    repository: string,
) {
    const source = new URL('../../references/viewer.json', import.meta.url)
    if (!existsSync(source)) return undefined
    return viewerSection(
        JSON.parse(readFileSync(source, 'utf8')),
        commit,
        runUrl,
        repository,
    )
}
