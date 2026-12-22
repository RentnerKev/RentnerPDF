import { expect, test } from 'bun:test'
import { viewerSection } from '../../lib/publish-viewer.ts'

const repository = 'https://github.com/RentnerKev/RentnerPDF'
const commit = 'a'.repeat(40)
const runUrl = `${repository}/actions/runs/123`
const samples = ['local', 'network'].flatMap((link) =>
    ['s2', 's3', 's12'].flatMap((id) =>
        ['rentner', 'iframe', 'react-pdf', 'pdfjs'].flatMap((viewer) =>
            Array.from({ length: 12 }, (_, round) => ({
                link,
                id,
                viewer,
                round,
                ms: (link === 'local' ? 120 : 420) - round * 10,
            })),
        ),
    ),
)
const result = {
    commit,
    run: '123',
    browser: '159.0.0.0',
    versions: { 'react-pdf': '11.1.0', 'pdfjs-dist': '6.5.438' },
    samples,
}

test('reports the median and nearest-rank p90 for every browser viewer and document', () => {
    const table = viewerSection(result, commit, runUrl, repository)
    expect(table).toContain(
        'RentnerPDF | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438',
    )
    expect(table?.match(/65 \/ 110 ms/g)).toHaveLength(12)
    expect(table?.match(/365 \/ 410 ms/g)).toHaveLength(12)
    expect(table).toMatch(/500-page statement, 10 Mbit\/s +\| 365 \/ 410 ms/)
    expect(table).toContain('500-page statement')
    expect(
        viewerSection(result, 'b'.repeat(40), runUrl, repository),
    ).toBeUndefined()
    expect(() =>
        viewerSection(result, commit, runUrl + '4', repository),
    ).toThrow('run')
})

test('keeps the report of a run that measured over localhost only', () => {
    const local = samples
        .filter(({ link }) => link === 'local')
        .map(({ id, viewer, round, ms }) => ({ id, viewer, round, ms }))
    const table = viewerSection(
        { ...result, samples: local },
        commit,
        runUrl,
        repository,
    )
    expect(table?.match(/65 \/ 110 ms/g)).toHaveLength(12)
    expect(table).toContain('PDF transfer over localhost.')
    expect(table).not.toContain('10 Mbit/s')
})

test('leaves the previous release out of the comparison with other viewers', () => {
    const baseline = samples
        .filter(({ viewer }) => viewer === 'rentner')
        .map((sample) =>
            Object.assign({}, sample, { viewer: 'baseline', ms: 1 }),
        )
    expect(
        viewerSection(
            { ...result, samples: [...baseline, ...samples] },
            commit,
            runUrl,
            repository,
        ),
    ).toBe(viewerSection(result, commit, runUrl, repository))
})

test('rejects missing, duplicate and invalid observations instead of using a partial sample', () => {
    for (const observations of [
        samples.slice(1),
        [...samples.slice(1), samples[1]],
        [{ ...samples[0], ms: 0 }, ...samples.slice(1)],
        [{ ...samples[0], ms: Infinity }, ...samples.slice(1)],
    ]) {
        expect(() =>
            viewerSection(
                { ...result, samples: observations },
                commit,
                runUrl,
                repository,
            ),
        ).toThrow('viewer')
    }
})
