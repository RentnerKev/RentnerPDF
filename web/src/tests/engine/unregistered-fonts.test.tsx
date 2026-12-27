// `UNREGISTERED_FONT` through the public API: every way to choose a font
// family, on the native and the WebAssembly engine. The rules are tested in
// core/tests/unregistered_fonts.rs.
import { describe, expect, test } from 'bun:test'
import { createEngine, Document, Page, Svg, Text } from '../../index.ts'
import type { EngineOptions } from '../../index.ts'
import { fixture } from '../fixtures.ts'

const openSans = fixture('fonts/OpenSans-Variable-Subset.ttf')
const theme = {
    '--font-brand': "'Open Sanz', sans-serif",
    '--font-mono': "'Open Sans', monospace",
}
const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="90" height="20">
    <text y="15" font-family="Lato, sans-serif">SVG</text>
</svg>`

function Report() {
    return (
        <Document>
            <Page>
                <Text>Default</Text>
                <Text className="font-sans">Sans</Text>
                <Text className="font-mono">Registered by the theme</Text>
                <Text className="font-brand">Theme token</Text>
                <Text className="font-['Inter']">Class</Text>
                <Text style={{ fontFamily: 'Roboto' }}>Style</Text>
                <Svg src={svg} />
                <Text className="font-bold font-['Inter']">Again</Text>
            </Page>
        </Document>
    )
}

describe.each<NonNullable<EngineOptions['backend']>>(['native', 'wasm'])(
    'families without a font on the %s engine',
    (backend) => {
        test.each([false, true])('are warnings, strict: %p', async (strict) => {
            const engine = await createEngine({
                backend,
                fonts: [openSans],
                strict,
                theme,
            })
            const { warnings } = await engine.renderDetailed(<Report />)
            const found = warnings
                .map(({ code, message, path, suggestion }) => ({
                    code,
                    family: /`([^`]+)`/.exec(message)?.[1],
                    path,
                    suggestion,
                }))
                .toSorted((a, b) => (a.path ?? '').localeCompare(b.path ?? ''))
            const code = 'UNREGISTERED_FONT'
            expect(found).toEqual([
                {
                    code,
                    family: 'Open Sanz',
                    path: 'pages[0].children[3]',
                    suggestion: 'Open Sans',
                },
                {
                    code,
                    family: 'Inter',
                    path: 'pages[0].children[4]',
                    suggestion: undefined,
                },
                {
                    code,
                    family: 'Roboto',
                    path: 'pages[0].children[5]',
                    suggestion: undefined,
                },
                {
                    code,
                    family: 'Lato',
                    path: 'pages[0].children[6]',
                    suggestion: undefined,
                },
            ])
        })
    },
)
