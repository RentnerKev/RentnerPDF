import { describe, expect, test } from 'bun:test'
import { readdirSync, readFileSync } from 'node:fs'
import { createEngine, type DocumentInput, renderToIr } from '../../index.ts'
import { corpusDocuments } from './documents.tsx'

// The corpus documents are the source of fixtures/documents/*.json, which the
// Rust snapshot, visual and determinism suites read. These tests keep both in
// sync and check the documents through the native binding.
const directory = new URL('../../../../fixtures/documents/', import.meta.url)

const committed = (name: string): DocumentInput =>
    JSON.parse(
        readFileSync(new URL(`${name}.json`, directory), 'utf8'),
    ) as DocumentInput

const same = (a: Uint8Array, b: Uint8Array): boolean =>
    Buffer.compare(a, b) === 0

describe('corpus documents', () => {
    test('fixtures/documents holds exactly the corpus', () => {
        const files = readdirSync(directory)
            .filter((file) => file.endsWith('.json'))
            .toSorted()
        expect(files).toEqual(
            corpusDocuments.map(({ name }) => `${name}.json`).toSorted(),
        )
    })

    describe.each(corpusDocuments)('$name', ({ name, element }) => {
        test('matches its committed IR (otherwise run `bun run fixtures:generate`)', async () => {
            expect(await renderToIr(element)).toEqual(committed(name))
        })

        test('renders without warnings', async () => {
            const engine = await createEngine({ strict: true })
            const result = await engine.renderDetailed(element)
            expect(result.warnings).toEqual([])
            expect(result.pageCount).toBeGreaterThan(0)
        })

        test('renders byte-identical PDFs from JSX, IR, repeated, concurrent and synchronous renders', async () => {
            const [engine, other] = await Promise.all([
                createEngine(),
                createEngine(),
            ])
            const expected = await engine.render(element)
            const variants = [
                await engine.render(committed(name)),
                await other.render(element),
                engine.renderSync(element),
                ...(await Promise.all(
                    Array.from({ length: 4 }, () => engine.render(element)),
                )),
            ]
            expect(variants.every((pdf) => same(pdf, expected))).toBe(true)
        })
    })
})
