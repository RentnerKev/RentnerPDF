// The root functions on existing PDFs in a Worker: they need no fonts, so
// they run without the bundled ones that a Worker cannot read. Placeholder
// data.
import {
    Document,
    type Engine,
    exportPages,
    getInvoiceFile,
    mergePdfs,
    Page,
    Text,
} from '@rentnerkev/pdf'

function isPdf(bytes: Uint8Array) {
    return new TextDecoder().decode(bytes.subarray(0, 5)) === '%PDF-'
}

/** The invoice file of a PDF, and the PDF exported and merged. */
export async function invoiceFile(engine: Engine): Promise<Response> {
    const pdf = await engine.render(
        <Document
            title="Invoice RE-1004"
            attachments={[
                {
                    name: 'factur-x.xml',
                    src: '<Invoice/>',
                    mimeType: 'text/xml',
                },
            ]}
        >
            <Page>
                <Text>Invoice RE-1004</Text>
            </Page>
        </Document>,
    )
    const invoice = await getInvoiceFile(pdf)
    const exported = await exportPages(pdf, { pages: [0] })
    const merged = await mergePdfs([pdf, exported])
    return Response.json({
        invoice: invoice && [
            invoice.name,
            new TextDecoder().decode(invoice.xml),
        ],
        exported: isPdf(exported),
        merged: isPdf(merged),
    })
}
