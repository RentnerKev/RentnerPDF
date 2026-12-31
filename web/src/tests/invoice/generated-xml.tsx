// The invoice of the tests about the full validation of generated XML.
import { expect } from 'bun:test'
import {
    Document,
    type Invoice,
    type InvoiceInput,
    type InvoiceLineInput,
    type InvoiceProfile,
    Page,
    RentnerPdfError,
    Text,
    type XmlInvoiceFinding,
} from '../../index.ts'

export const line = {
    name: 'Consulting',
    unitCode: 'HUR',
    quantity: '2',
    unitPrice: '80.00',
    tax: { category: 'S', rate: '19' },
} satisfies InvoiceLineInput

/** A valid XRechnung; placeholder data only. */
export const input = {
    number: 'INV-2026-376',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    currency: 'EUR',
    buyerReference: 'BUYER-376',
    seller: {
        name: 'Example Seller',
        address: {
            line1: 'Example Street 1',
            city: 'Berlin',
            postalCode: '10115',
            countryCode: 'DE',
        },
        vatId: 'DE123456789',
        electronicAddress: { id: 'seller@example.com', scheme: 'EM' },
        contact: {
            name: 'Accounts Receivable',
            telephone: '+49 30 12345678',
            email: 'accounts@example.com',
        },
    },
    buyer: {
        name: 'Example Buyer',
        address: {
            line1: 'Example Street 2',
            city: 'Hamburg',
            postalCode: '20095',
            countryCode: 'DE',
        },
        electronicAddress: { id: 'buyer@example.com', scheme: 'EM' },
    },
    payment: { iban: 'DE02120300000000202051' },
    lines: [line],
} satisfies InvoiceInput

/** A PDF with the invoice's XML of `profile`. */
export function invoiceDocument(invoice: Invoice, profile: InvoiceProfile) {
    return (
        <Document
            title={`Invoice ${invoice.number}`}
            lang="en"
            creationDate="2026-12-01T09:30:00+01:00"
            eInvoice={{ invoice, profile }}
        >
            <Page>
                <Text>Invoice</Text>
            </Page>
        </Document>
    )
}

/** The error of `run`, which has to throw. */
export function thrown(run: () => unknown): unknown {
    try {
        run()
    } catch (error) {
        return error
    }
    throw new Error('Expected an error')
}

/** The findings that a full validation error lists in `details.findings`. */
function findingsOf(error: unknown): XmlInvoiceFinding[] {
    expect(error).toBeInstanceOf(RentnerPdfError)
    const findings = (error as RentnerPdfError).details?.findings
    expect(findings).toBeString()
    return JSON.parse(findings ?? '[]') as XmlInvoiceFinding[]
}

/** Expects the error of the full validation for `rule`. */
export function expectBroken(error: unknown, rule: string): void {
    expect(error).toMatchObject({
        code: 'INVOICE_INVALID',
        details: { rule, validation: 'full' },
    })
    const finding = findingsOf(error).find((each) => each.rule === rule)
    expect(finding).toMatchObject({ severity: 'error' })
    expect(finding?.fields.length).toBeGreaterThan(0)
    expect(finding?.message).toBeString()
    expect((error as RentnerPdfError).issues).toContainEqual({
        rule,
        path: finding!.path,
        message: finding!.message,
    })
    expect((error as Error).message).toContain(rule)
}
