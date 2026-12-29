import { PdfPreview, type PreviewRender } from '@rentnerkev/pdf/react'
import type { InvoiceDraft } from '../../pdf/invoice-draft.ts'
import { InvoiceForm } from './Components/InvoiceForm.tsx'
import { useInvoiceEditorLogic } from './Hooks/useInvoiceEditorLogic.ts'

/** A form next to the pages of its invoice. The toolbar downloads the PDF. */
export function InvoiceEditor({
    render,
}: {
    /** The URL of the preview route, or a function that renders. */
    render: string | PreviewRender<InvoiceDraft>
}) {
    const { state, handler, refs } = useInvoiceEditorLogic()

    return (
        <div className="grid h-full grid-rows-2 md:grid-cols-[24rem_1fr] md:grid-rows-1">
            <InvoiceForm state={state} handler={handler} refs={refs} />
            <PdfPreview
                input={state.draft}
                render={render}
                onElementClick={handler.handleElementClick}
                onError={console.error}
                toolbar
                fileName={`invoice-${state.draft.number}.pdf`}
                className="h-full w-full"
                fallback={<p className="p-6">Rendering …</p>}
                error={(error) => (
                    <p role="alert" className="p-6">
                        {String(error)}
                    </p>
                )}
            />
        </div>
    )
}
