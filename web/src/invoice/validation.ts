import { invoiceDocument } from './document-symbol.ts'
import { inputRule, invoiceErrors } from './issues.ts'
import { invoiceProfileCache } from './profile-cache.ts'
import type {
    Invoice,
    InvoiceIssue,
    InvoiceLineCharge,
    InvoiceProfile,
    InvoiceTax,
    InvoiceValidationOptions,
} from './Types/invoice.types.ts'

/** Whether `profile` is one of the supported e-invoice profiles. */
export function isInvoiceProfile(profile: unknown): profile is InvoiceProfile {
    return profile === 'EN 16931' || profile === 'XRECHNUNG'
}

/** The input that sets the VAT of the line, allowance or charge at `path`. */
export function taxPath(
    tax: InvoiceTax,
    invoiceDefault: InvoiceTax | undefined,
    path: string,
): string {
    return tax === invoiceDefault ? 'tax' : `${path}.tax`
}

type Report = (rule: string, path: string, message: string) => void

/** The rules about the seller and about the rate, by what has the VAT. */
const taxRules = {
    line: ['02', '05'],
    allowance: ['03', '06'],
    charge: ['04', '07'],
} as const

function validateTax(
    invoice: Invoice,
    tax: InvoiceTax,
    path: string,
    origin: keyof typeof taxRules,
    report: Report,
): void {
    const category = tax.category
    const [registration, rate] = taxRules[origin]
    const registrationRule = `BR-${category}-${registration}`
    if (
        invoice.seller.vatId === undefined &&
        invoice.seller.taxRegistrationId === undefined
    ) {
        report(
            registrationRule,
            'seller.vatId',
            'Specify a seller VAT or tax registration identifier',
        )
    }
    if (
        category === 'AE' &&
        invoice.buyer.vatId === undefined &&
        invoice.buyer.legalRegistrationId === undefined
    ) {
        report(
            registrationRule,
            'buyer.vatId',
            'Reverse charge requires a buyer VAT or legal registration identifier',
        )
    }
    const zeroRate = tax.rate === '0'
    if (category === 'S' ? zeroRate : !zeroRate) {
        const rateRule = `BR-${category}-${rate}`
        const message =
            category === 'S'
                ? 'Standard-rated VAT requires a positive rate'
                : `VAT category ${category} requires a zero rate`
        report(rateRule, `${path}.rate`, message)
    }
}

/** Every charge needs a reason; an allowance without one is a discount. */
function validateChargeReasons(
    charges: readonly InvoiceLineCharge[],
    rule: 'BR-38' | 'BR-44',
    path: string,
    report: Report,
): void {
    for (const [index, { reason, reasonCode }] of charges.entries()) {
        if (reason !== undefined || reasonCode !== undefined) continue
        report(
            rule,
            `${path}[${index}].reason`,
            'Specify a reason or reason code for the charge, such as "Shipping"',
        )
    }
}

function validateBreakdown(
    tax: InvoiceTax,
    path: string,
    report: Report,
): void {
    const reasonPresent =
        tax.exemptionReason !== undefined ||
        tax.exemptionReasonCode !== undefined
    switch (tax.category) {
        case 'E':
            if (!reasonPresent) {
                report(
                    'BR-E-10',
                    `${path}.exemptionReason`,
                    'Exempt VAT requires an exemption reason or reason code',
                )
            }
            break
        case 'AE':
            if (tax.exemptionReasonCode !== 'VATEX-EU-AE') {
                report(
                    'BR-AE-10',
                    `${path}.exemptionReasonCode`,
                    'Reverse charge requires the VATEX-EU-AE exemption reason code',
                )
            }
            break
        case 'S':
        case 'Z':
            if (reasonPresent) {
                report(
                    `BR-${tax.category}-10`,
                    `${path}.exemptionReason`,
                    'This VAT category does not allow an exemption reason',
                )
            }
            break
    }
}

function validateXRechnung(invoice: Invoice, report: Report): void {
    if (invoice.payment === undefined) {
        report('BR-DE-1', 'payment', 'XRechnung requires payment instructions')
    }
    if (
        invoice.payment?.meansCode === '59' &&
        invoice.payment.debitedIban === undefined
    ) {
        report(
            'BR-DE-31',
            'payment.debitedIban',
            'XRechnung requires the account of the buyer for a direct debit',
        )
    }
    if (invoice.seller.contact === undefined) {
        report(
            'BR-DE-2',
            'seller.contact',
            'XRechnung requires the seller contact',
        )
    }
    if (invoice.buyerReference === undefined) {
        report(
            'BR-DE-15',
            'buyerReference',
            'XRechnung requires a buyer reference',
        )
    }
    if (invoice.buyer.electronicAddress === undefined) {
        report(
            'PEPPOL-EN16931-R010',
            'buyer.electronicAddress',
            'XRechnung requires the buyer electronic address',
        )
    }
    if (invoice.seller.electronicAddress === undefined) {
        report(
            'PEPPOL-EN16931-R020',
            'seller.electronicAddress',
            'XRechnung requires the seller electronic address',
        )
    }
}

function validationIssues(
    invoice: Invoice,
    profile: InvoiceProfile | undefined,
): readonly InvoiceIssue[] {
    if (!isInvoiceProfile(profile)) {
        return [
            {
                rule: inputRule,
                path: 'profile',
                message: 'Expected the EN 16931 or XRECHNUNG profile',
            },
        ]
    }
    const cache = invoiceProfileCache(invoice, profile)
    if (
        cache === undefined &&
        (typeof invoice !== 'object' ||
            invoice === null ||
            typeof Object.getOwnPropertyDescriptor(invoice, invoiceDocument)
                ?.value !== 'function' ||
            !Object.isFrozen(invoice))
    ) {
        return [
            {
                rule: inputRule,
                path: 'invoice',
                message: 'Expected an invoice from createInvoice()',
            },
        ]
    }
    if (cache?.issues !== undefined) return cache.issues
    const issues = collectIssues(invoice, profile)
    if (cache !== undefined) cache.issues = issues
    return issues
}

function collectIssues(
    invoice: Invoice,
    profile: InvoiceProfile,
): InvoiceIssue[] {
    const issues = new Map<string, InvoiceIssue>()
    function report(rule: string, path: string, message: string): void {
        issues.set(`${rule}:${path}`, { rule, path, message })
    }
    if (
        invoice.seller.id === undefined &&
        invoice.seller.legalRegistrationId === undefined &&
        invoice.seller.vatId === undefined
    ) {
        report(
            'BR-CO-26',
            'seller.id',
            'Specify a seller identifier, legal registration identifier or VAT identifier',
        )
    }
    if (
        // Nothing is due after a prepaid amount of the total or more.
        invoice.totals.payableAmount !== '0.00' &&
        !invoice.totals.payableAmount.startsWith('-') &&
        invoice.dueDate === undefined &&
        invoice.paymentTerms === undefined
    ) {
        report(
            'BR-CO-25',
            'dueDate',
            'Specify a due date or payment terms for a positive amount due',
        )
    }
    for (const [index, { tax, charges }] of invoice.lines.entries()) {
        const path = `lines[${index}]`
        const pathOfTax = taxPath(tax, invoice.tax, path)
        validateTax(invoice, tax, pathOfTax, 'line', report)
        validateChargeReasons(charges, 'BR-44', `${path}.charges`, report)
    }
    validateChargeReasons(invoice.charges, 'BR-38', 'charges', report)
    for (const [index, { tax }] of invoice.charges.entries()) {
        const path = taxPath(tax, invoice.tax, `charges[${index}]`)
        validateTax(invoice, tax, path, 'charge', report)
    }
    for (const [index, { tax }] of invoice.allowances.entries()) {
        const path = taxPath(tax, invoice.tax, `allowances[${index}]`)
        validateTax(invoice, tax, path, 'allowance', report)
    }
    for (const [index, { tax }] of invoice.taxBreakdown.entries()) {
        validateBreakdown(tax, `taxBreakdown[${index}].tax`, report)
    }
    if (profile === 'XRECHNUNG') validateXRechnung(invoice, report)
    return [...issues.values()]
}

/**
 * @experimental Checks a basic set of EN 16931 and XRechnung business rules
 * on an `Invoice`, with the path of the input that breaks each, such as
 * `seller.vatId`. It runs synchronously in every runtime, without loading
 * the validation module, so a form can show the issues as they arise.
 *
 * It keeps this set on purpose: the full rules check XML, name business
 * terms and XML positions instead of input paths, and differ by syntax
 * (CII or UBL). The outputs (`invoiceToXml()` and `eInvoice` on
 * `Document`) check this set first and then the XML they write with the
 * full rules; `validateXmlInvoice()` checks XML from any producer.
 */
export function validateInvoice(
    invoice: Invoice,
    options: InvoiceValidationOptions,
): readonly InvoiceIssue[] {
    return validationIssues(invoice, options?.profile).map(
        ({ rule, path, message }) => ({ rule, path, message }),
    )
}

/**
 * Throws one error that names every basic rule the invoice breaks, and the
 * `syntaxIssues`: what the syntax of the output cannot express.
 */
export function assertValidInvoice(
    invoice: Invoice,
    profile: InvoiceProfile,
    syntaxIssues: (invoice: Invoice) => readonly InvoiceIssue[] = () => [],
): void {
    const found = validationIssues(invoice, profile)
    // Without an invoice from createInvoice(), nothing else can be checked.
    const issues =
        found[0]?.rule === inputRule
            ? found
            : [...found, ...syntaxIssues(invoice)]
    const [first] = issues
    if (first === undefined) return
    throw invoiceErrors(
        issues,
        first.rule === inputRule ? undefined : { validation: 'basic' },
    )
}
