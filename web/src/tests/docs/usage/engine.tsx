// Snippets of docs/usage.md: engines, backends and render methods.
// #region create
import { readFile } from 'node:fs/promises'
import { createEngine } from '@rentnerkev/pdf'

// Create the engine once (at startup) and reuse it for every render: it
// keeps fonts, parsed classes and decoded images between renders.
export const engine = await createEngine({
    fonts: [
        await readFile('fonts/Brand-Regular.ttf'),
        await readFile('fonts/Brand-Bold.ttf'),
    ],
    theme: { '--color-brand': '#0f766e' },
    strict: process.env.NODE_ENV === 'development',
})
// #endregion create

// #region render
import { Document, Page, Text } from '@rentnerkev/pdf'

const letter = (
    <Document title="Letter">
        <Page size="A4" className="p-page">
            <Text className="text-brand">Dear Ms Musterfrau,</Text>
        </Page>
    </Document>
)

// Off the event loop on the native backend.
const pdf: Uint8Array = await engine.render(letter)

// Page count, warnings and wrap diagnostics as well.
const { pageCount, warnings, diagnostics } = await engine.renderDetailed(letter)

// On the calling thread; components must be synchronous.
const sameBytes: Uint8Array = engine.renderSync(letter)
// #endregion render

// #region backend
const wasm = await createEngine({ backend: 'wasm' })
const backend = wasm.backend // 'wasm'; 'auto' gives 'native' where the addon loads
// #endregion backend

export { backend, diagnostics, pageCount, pdf, sameBytes, warnings }
