import { describe, expect, test } from 'bun:test'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { createEngine } from '../../index.ts'
import { fixture, fixtureDocument } from '../fixtures.ts'
import { same } from '../same-bytes.ts'
import { corpusDocuments } from './documents.tsx'
import { corpusFonts, corpusTheme } from './theme.ts'
import { corpusWire } from './wire.ts'

// The corpus documents are the source of fixtures/documents, which the Rust
// snapshot, visual and determinism suites read. These tests keep both in sync
// and check the documents through the native binding; the WebAssembly parity
// test (web/src/tests/wasm/parity.test.tsx) renders them with both backends.
const directory = new URL('../../../../fixtures/documents/', import.meta.url)

function committedJson(file: string): unknown {
    return JSON.parse(readFileSync(new URL(file, directory), 'utf8'))
}

function committedAssets(name: string): unknown {
    return existsSync(new URL(`${name}.assets.json`, directory))
        ? committedJson(`${name}.assets.json`)
        : []
}

describe('corpus documents', () => {
    test('fixtures/documents holds exactly the corpus', () => {
        const documents = readdirSync(directory)
            .filter(
                (file) =>
                    file.endsWith('.json') && !file.endsWith('.assets.json'),
            )
            .toSorted()
        expect(documents).toEqual(
            corpusDocuments.map(({ name }) => `${name}.json`).toSorted(),
        )
    })

    describe.each(corpusDocuments)('$name', ({ name, element }) => {
        test('matches its committed IR and assets (otherwise run `bun run fixtures:generate`)', async () => {
            const wire = await corpusWire(name, element)
            expect(wire.ir).toEqual(committedJson(`${name}.json`))
            // eslint-disable-next-line @typescript-eslint/no-unnecessary-type-arguments -- without it, `expect` infers the asset paths and rejects the committed list
            expect<unknown>(wire.assets).toEqual(committedAssets(name))
            for (const [path, bytes] of wire.channel) {
                expect(same(fixture(path), bytes)).toBe(true)
            }
        })

        test('renders without unexpected warnings', async () => {
            const engine = await createEngine({
                strict: true,
                fonts: corpusFonts,
                theme: corpusTheme,
            })
            expect(engine.themeWarnings).toEqual([])
            const result = await engine.renderDetailed(element)
            // `s6-fonts` asks for an unknown family to show the default one.
            expect(result.warnings.map(({ code }) => code)).toEqual(
                name === 's6-fonts' ? ['UNREGISTERED_FONT'] : [],
            )
            expect(result.pageCount).toBeGreaterThan(0)
        })

        test('renders byte-identical PDFs from JSX, IR, repeated, concurrent and synchronous renders', async () => {
            const [engine, other] = await Promise.all([
                createEngine({
                    backend: 'native',
                    fonts: corpusFonts,
                    theme: corpusTheme,
                }),
                createEngine({
                    backend: 'native',
                    fonts: corpusFonts,
                    theme: corpusTheme,
                }),
            ])
            const expected = await engine.render(element)
            const variants = [
                await engine.render(fixtureDocument(name, 'documents')),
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
