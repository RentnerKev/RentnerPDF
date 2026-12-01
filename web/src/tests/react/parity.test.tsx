/** @jsxImportSource react */
// Scenario parity (D-09): the same document through the own JSX runtime and
// through React gives byte-identical PDFs, for a scenario written once for
// both paths and for every corpus document, with the corpus theme (app
// tokens) like every corpus engine. The WebAssembly parity test
// (web/src/tests/wasm/parity.test.tsx) renders the React path on both backends.
import { beforeAll, describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { createElement as createReactElement } from 'react'
import { createEngine, type Engine } from '../../index.ts'
import { jsx } from '../../jsx-runtime.ts'
import { renderToPdf } from '../../react.ts'
import { corpusDocuments } from '../corpus/documents.tsx'
import { corpusFonts, corpusTheme } from '../corpus/theme.ts'
import { fixture } from '../fixtures.ts'
import { toReact } from './own-to-react.ts'
import { Invoice as OwnInvoice } from './scenarios/invoice.own.tsx'
import { Invoice as ReactInvoice } from './scenarios/invoice.react.tsx'

let native: Engine

beforeAll(async () => {
    native = await createEngine({
        backend: 'native',
        fonts: corpusFonts,
        theme: corpusTheme,
    })
})

const same = (a: Uint8Array, b: Uint8Array): boolean =>
    Buffer.compare(a, b) === 0

const logo = fixture('images/rgb.png')

/** The part of a scenario file below its marker. */
const sharedBody = (file: string): string => {
    const source = readFileSync(
        new URL(`./scenarios/${file}`, import.meta.url),
        'utf8',
    )
    const [, shared] = source.split('// --- shared body ---\n')
    if (shared === undefined) throw new Error(`${file} has no marker`)
    return shared
}

describe('scenario parity', () => {
    test('the scenario files differ only in pragma and imports', () => {
        expect(sharedBody('invoice.react.tsx')).toBe(
            sharedBody('invoice.own.tsx'),
        )
    })

    test('the invoice renders the same bytes through both paths', async () => {
        const own = await native.render(jsx(OwnInvoice, { logo }))
        const viaReact = await renderToPdf(
            createReactElement(ReactInvoice, { logo }),
            { engine: native },
        )
        expect(same(viaReact, own)).toBe(true)
    })

    test("React renders honour the engine's theme", async () => {
        const themes = corpusDocuments.find(({ name }) => name === 'themes')
        if (themes === undefined) throw new Error('no themes corpus document')
        const plain = await createEngine({ backend: 'native' })
        const element = toReact(themes.element)
        const themed = await renderToPdf(element, { engine: native })
        const unthemed = await renderToPdf(element, { engine: plain })
        // The app tokens change the output, the same way in both paths.
        expect(same(themed, unthemed)).toBe(false)
        expect(same(themed, await native.render(themes.element))).toBe(true)
        expect(same(unthemed, await plain.render(themes.element))).toBe(true)
    })

    describe.each(corpusDocuments)('corpus document $name', ({ element }) => {
        test('renders the same bytes through React', async () => {
            const own = await native.render(element)
            const viaReact = await renderToPdf(toReact(element), {
                engine: native,
            })
            expect(same(viaReact, own)).toBe(true)
        }, 60_000)
    })
})
