import { PdfPreview } from '@rentnerkev/pdf/react'
import { PdfViewer } from '@rentnerkev/pdf/viewer'
import { Hint } from './hint.tsx'

const draft = { number: 'RE-2026-0042', waitMs: 0 }

/**
 * The page of the tests that change a document while it is open. The consumer
 * check adds its route for `vite dev` only: a build with a viewer ships the
 * viewer's engine, and the builds of this app must hold none.
 */
export function Documents() {
    return (
        <main className="grid h-screen grid-cols-2 grid-rows-[auto_1fr]">
            <form className="col-span-2 p-4">
                <label>
                    Notiz <input name="note" className="border" />
                </label>
                <Hint />
            </form>
            <PdfViewer source="/api/invoices/RE-2026-0042" />
            <PdfPreview input={draft} render="/api/preview" />
        </main>
    )
}
