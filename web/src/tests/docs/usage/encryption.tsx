// Snippets of docs/usage.md: PDFs with a password and permissions.
// #region password
import { createEngine, Document, Page, Text } from '@rentnerkev/pdf'

const engine = await createEngine()

export function payslipPdf(employee: { name: string; pdfPassword: string }) {
    return engine.render(
        <Document title="Payslip">
            <Page size="A4" className="p-page">
                <Text>{employee.name}</Text>
            </Page>
        </Document>,
        { encryption: { userPassword: employee.pdfPassword } },
    )
}
// #endregion password

// #region permissions
import { mergePdfs } from '@rentnerkev/pdf'

/** Everybody can open the offer; readers are asked not to let them copy it. */
export function readOnly(pdf: Uint8Array, ownerPassword: string) {
    return mergePdfs([pdf], {
        encryption: {
            ownerPassword,
            permissions: { copy: false, modify: false, annotate: false },
        },
    })
}
// #endregion permissions
