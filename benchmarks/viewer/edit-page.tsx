/** @jsxImportSource react */
// The page of the edit-to-visible measurement. `prepare.ts` builds it twice:
// with this package and with the release in `rentnerpdf-baseline`.
import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import { flushSync } from 'react-dom'
import { createWorkerEngine } from '../../dist/index.js'
import { PdfPreview, type PreviewRenderOptions } from '../../dist/react.js'
import { editDocument, type EditDocument } from './edit-documents.ts'

declare global {
    interface Window {
        edit(count: number): void
    }
}

const query = new URLSearchParams(location.search)
const name: EditDocument =
    query.get('document') === 'report' ? 'report' : 'invoice'
/** Where this version has its page, worker and assets. */
const base = new URL('.', import.meta.url).href
const fill = { width: '100%', height: '100%' }

function workerEngine() {
    return createWorkerEngine({
        worker: new Worker(base + 'edit-worker.js', { type: 'module' }),
        assetBaseUrl: base,
    })
}
let engine: ReturnType<typeof workerEngine> | undefined
function pdfEngine() {
    return (engine ??= workerEngine())
}

async function renderInWorker(count: number, options: PreviewRenderOptions) {
    return (await pdfEngine()).renderPreview(editDocument(name, count), options)
}

function renderOnServer(
    count: number,
    { request, signal }: PreviewRenderOptions,
) {
    return fetch('/preview', {
        method: 'POST',
        body: JSON.stringify({ name, count, request }),
        signal,
    })
}

function Editor() {
    const [count, setCount] = useState(0)
    window.edit = (next) => flushSync(() => setCount(next))
    const route = query.get('route')
    return route === 'files' ? (
        <PdfPreview
            document={editDocument(name, count)}
            engine={pdfEngine}
            style={fill}
        />
    ) : (
        <PdfPreview
            input={count}
            render={route === 'server' ? renderOnServer : renderInWorker}
            initialScale={1}
            style={fill}
        />
    )
}

createRoot(document.getElementById('viewer')!).render(<Editor />)
