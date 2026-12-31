import { PdfPreview, type PdfPreviewOptions } from '@rentnerkev/pdf/react'
import { Invoice } from '../../pdf/invoice.tsx'
import { InvoiceForm } from './Components/InvoiceForm.tsx'
import { useInvoiceEditorLogic } from './Hooks/useInvoiceEditorLogic.ts'

/** A form next to the pages of its invoice. The toolbar downloads the PDF. */
export function InvoiceEditor({
    isLocal = false,
}: {
    /** The page renders the invoice itself, and the draft stays in it. */
    isLocal?: boolean
}) {
    const { state, handler, refs } = useInvoiceEditorLogic()
    const options: PdfPreviewOptions = {
        onElementClick: handler.handleElementClick,
        onError: console.error,
        toolbar: true,
        fileName: `invoice-${state.draft.number}.pdf`,
        className: 'h-full w-full',
        fallback: <p className="p-6">Rendering …</p>,
        error: (error) => (
            <p role="alert" className="p-6">
                {String(error)}
            </p>
        ),
    }

    return (
        <div className="grid h-full grid-rows-2 md:grid-cols-[24rem_1fr] md:grid-rows-1">
            <InvoiceForm state={state} handler={handler} refs={refs} />
            {isLocal ? (
                <PdfPreview
                    document={<Invoice {...state.draft} />}
                    {...options}
                />
            ) : (
                <PdfPreview
                    input={state.draft}
                    render="/api/invoice-preview"
                    {...options}
                />
            )}
        </div>
    )
}
