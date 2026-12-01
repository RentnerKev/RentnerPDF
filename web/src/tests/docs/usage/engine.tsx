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

// #region options
// A service that renders documents from untrusted input: four threads,
// tighter limits and a larger cache of shaped text.
export const service = await createEngine({
    threads: 4,
    cache: { shapedRunsMax: 50_000 },
    limits: { maxPages: 500, maxImagePixels: 25_000_000 },
})

// Trusted batch jobs can lift every limit.
export const batchJobs = await createEngine({ limits: 'unlimited' })
// #endregion options

// #region cancel
import { RentnerPdfError } from '@rentnerkev/pdf'

// The client went away: the render rejects with ABORTED at once, and the
// native engine stops at its next page or paragraph.
const controller = new AbortController()
const rendering = engine.render(letter, { signal: controller.signal })
controller.abort()
let cancelled = ''
try {
    await rendering
} catch (error) {
    if (error instanceof RentnerPdfError) cancelled = error.code // 'ABORTED'
}

// A time limit for one render.
const inTime = await engine.render(letter, {
    signal: AbortSignal.timeout(10_000),
})
// #endregion cancel

// #region many
const names = ['Ms Musterfrau', 'Mr Mustermann', 'Dr Beispiel']

// Results arrive in input order as they are ready. The next document is
// read only when a slot is free, so a generator of 100,000 letters needs
// the memory of a few; a failed document does not end the batch.
let batchPages = 0
for await (const result of engine.renderMany(
    names.map((name) => (
        <Document title="Letter">
            <Page size="A4" className="p-page">
                <Text>Dear {name},</Text>
            </Page>
        </Document>
    )),
)) {
    if (result.ok)
        batchPages += result.pageCount // and store result.pdf
    else console.error(`letter ${result.index} failed`, result.error)
}
// #endregion many

// #region stream
// The PDF as a stream of chunks, for example as a response body.
export const download = (): Response =>
    new Response(engine.renderToStream(letter), {
        headers: { 'content-type': 'application/pdf' },
    })
// #endregion stream

export {
    backend,
    batchPages,
    cancelled,
    diagnostics,
    inTime,
    pageCount,
    pdf,
    sameBytes,
    warnings,
}
