// openInvoice() in this browser: XML, and PDFs whose XML the worker of the
// page takes out. The page has no engine and no option of the Vite plugin for
// one.
import {
    createWorkerEngine,
    document as pdfDocument,
    openInvoice,
    page,
    text,
} from '@rentnerkev/pdf'
import { handWrittenCii } from './xml-invoices.ts'

const invoicePdf = pdfDocument(
    {
        title: 'Credit note',
        attachments: [
            {
                name: 'factur-x.xml',
                src: handWrittenCii,
                mimeType: 'text/xml',
            },
        ],
    },
    [page({}, [text('Credit note')])],
)

async function summary(file: File) {
    const received = await openInvoice(file)
    if (!received.invoice) return received.code
    const { valid, message } = await received.validate()
    const view = await received.toPdf({ locale: 'de' })
    return {
        number: received.invoice.number,
        type: received.invoice.type,
        fileName: received.fileName,
        valid,
        unvalidated: message !== undefined,
        view: new TextDecoder().decode(view.subarray(0, 5)),
    }
}

export async function receivedInvoice() {
    const engine = await createWorkerEngine()
    try {
        const [pdf, encrypted] = await Promise.all([
            engine.render(invoicePdf),
            engine.render(invoicePdf, {
                encryption: { userPassword: 'example' },
            }),
        ])
        return {
            xml: await summary(new File([handWrittenCii], 'invoice.xml')),
            pdf: await summary(new File([pdf], 'invoice.pdf')),
            encrypted: await summary(new File([encrypted], 'secret.pdf')),
            other: await summary(new File(['GIF89a'], 'picture.gif')),
        }
    } finally {
        await engine.close()
    }
}
