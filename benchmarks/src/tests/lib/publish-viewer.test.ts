import { expect, test } from 'bun:test'
import { viewerSections } from '../../lib/publish-viewer.ts'

const repository = 'https://github.com/RentnerKev/RentnerPDF'
const commit = 'a'.repeat(40)
const runUrl = `${repository}/actions/runs/123`
const everyDocument = ['s2', 's3', 's12', 's3-pdfmake']
const samples = (
    [
        ['local', everyDocument, 120],
        ['network', everyDocument, 420],
        ['preload', ['s2', 's12'], 320],
        ['cached', ['s2', 's12'], 220],
    ] as const
).flatMap(([link, ids, slowest]) =>
    ids.flatMap((id) =>
        ['rentner', 'iframe', 'react-pdf', 'pdfjs']
            .filter((viewer) => link !== 'preload' || viewer !== 'iframe')
            .flatMap((viewer) =>
                Array.from({ length: 12 }, (_, round) => ({
                    link,
                    id,
                    viewer,
                    round,
                    ms: slowest - round * 10,
                })),
            ),
    ),
)
const drawing = {
    samples: ['s3', 's12', 's3-pdfmake'].flatMap((id) =>
        [1, 2].flatMap((scale) =>
            ['rentner', 'baseline', 'pdfjs'].flatMap((viewer) =>
                Array.from({ length: 12 }, (_, round) => ({
                    id,
                    scale,
                    viewer,
                    round,
                    ms: (viewer === 'pdfjs' ? 7 : 4) * scale - round / 5,
                })),
            ),
        ),
    ),
}
const result = {
    commit,
    run: '123',
    browser: '159.0.0.0',
    versions: { 'react-pdf': '11.1.0', 'pdfjs-dist': '6.5.438' },
    samples,
    drawing,
}

test('reports the median and nearest-rank p90 for every browser viewer and document', () => {
    const table = viewerSections(result, commit, runUrl, repository)?.report
    expect(table).toContain(
        'RentnerPDF | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438',
    )
    expect(table?.match(/65 \/ 110 ms/g)).toHaveLength(16)
    expect(table?.match(/365 \/ 410 ms/g)).toHaveLength(16)
    expect(table).toMatch(/500-page statement, 10 Mbit\/s +\| 365 \/ 410 ms/)
    expect(table).toMatch(/report by pdfmake +\| 65 \/ 110 ms/)
    // Chromium has its viewer already, so there is nothing to preload.
    expect(table).toMatch(/invoice.*preload hint +\| 265 \/ 310 ms +\| – +\|/)
    expect(table).toMatch(/statement.*second visit +\| 165 \/ 210 ms/)
    expect(
        viewerSections(result, 'b'.repeat(40), runUrl, repository),
    ).toBeUndefined()
    expect(() =>
        viewerSections(result, commit, runUrl + '4', repository),
    ).toThrow('run')
})

test('gives the README one table with three documents over localhost', () => {
    const readme = viewerSections(result, commit, runUrl, repository)?.readme
    const rows = readme?.split('\n').filter((line) => line.startsWith('|'))
    expect(rows).toHaveLength(5)
    expect(rows?.[2]).toMatch(/^\| 1-page invoice +\| 65 \/ 110 ms/)
    expect(rows?.[3]).toMatch(/^\| 100-page text report +\| 65 \/ 110 ms/)
    expect(rows?.[4]).toMatch(/^\| 500-page statement +\| 65 \/ 110 ms/)
    expect(readme).toStartWith('### PDF viewers\n')
    expect(readme).toEndWith('PDF transfer over localhost.')
})

test('reports how fast the viewers draw, for each zoom level', () => {
    const table = viewerSections(result, commit, runUrl, repository)?.report
    expect(table).toMatch(
        /Drawing a page.*RentnerPDF +\| PDF\.js 6\.5\.438 +\|/,
    )
    expect(table).toMatch(
        /500-page statement, 100% +\| 2\.9 \/ 3\.8 ms +\| 5\.9 \/ 6\.8 ms/,
    )
    expect(table).toMatch(
        /by pdfmake, 200% +\| 6\.9 \/ 7\.8 ms +\| 12\.9 \/ 13\.8 ms/,
    )
    for (const incomplete of [undefined, { samples: drawing.samples.slice(1) }])
        expect(() =>
            viewerSections(
                { ...result, drawing: incomplete },
                commit,
                runUrl,
                repository,
            ),
        ).toThrow('drawing')
})

test('keeps the report of a run that measured over localhost only', () => {
    const local = samples
        .filter(({ link, id }) => link === 'local' && id !== 's3-pdfmake')
        .map(({ id, viewer, round, ms }) => ({ id, viewer, round, ms }))
    const sections = viewerSections(
        { ...result, samples: local, drawing: undefined },
        commit,
        runUrl,
        repository,
    )
    const table = sections?.report
    expect(table?.match(/65 \/ 110 ms/g)).toHaveLength(12)
    expect(sections?.readme.match(/65 \/ 110 ms/g)).toHaveLength(12)
    expect(table).toContain('PDF transfer over localhost.')
    expect(table).not.toContain('10 Mbit/s')
    expect(table).not.toContain('Drawing')
})

test('leaves the previous release out of the comparison with other viewers', () => {
    const baseline = samples
        .filter(({ viewer }) => viewer === 'rentner')
        .map((sample) =>
            Object.assign({}, sample, { viewer: 'baseline', ms: 1 }),
        )
    expect(
        viewerSections(
            { ...result, samples: [...baseline, ...samples] },
            commit,
            runUrl,
            repository,
        ),
    ).toEqual(viewerSections(result, commit, runUrl, repository))
})

test('rejects missing, duplicate and invalid observations instead of using a partial sample', () => {
    for (const observations of [
        samples.slice(1),
        [...samples.slice(1), samples[1]],
        [{ ...samples[0], ms: 0 }, ...samples.slice(1)],
        [{ ...samples[0], ms: Infinity }, ...samples.slice(1)],
    ]) {
        expect(() =>
            viewerSections(
                { ...result, samples: observations },
                commit,
                runUrl,
                repository,
            ),
        ).toThrow('viewer')
    }
})
