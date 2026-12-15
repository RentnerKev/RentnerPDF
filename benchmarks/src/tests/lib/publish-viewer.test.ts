import { expect, test } from 'bun:test'
import { viewerSection } from '../../lib/publish-viewer.ts'

const repository = 'https://github.com/RentnerKev/RentnerPDF'
const commit = 'a'.repeat(40)
const runUrl = `${repository}/actions/runs/123`
const samples = ['s2', 's3', 's12'].flatMap((id) =>
    ['rentner', 'iframe', 'react-pdf', 'pdfjs'].flatMap((viewer) =>
        Array.from({ length: 12 }, (_, round) => ({
            id,
            viewer,
            round,
            ms: 120 - round * 10,
        })),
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
    expect(table).toContain('500-page statement')
    expect(
        viewerSection(result, 'b'.repeat(40), runUrl, repository),
    ).toBeUndefined()
    expect(() =>
        viewerSection(result, commit, runUrl + '4', repository),
    ).toThrow('run')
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
