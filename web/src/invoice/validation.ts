import { invoiceDocument } from './document-symbol.ts'
import { inputRule, invoiceErrors } from './issues.ts'
import { invoiceProfileCache } from './profile-cache.ts'
import type {
    Invoice,
    InvoiceIssue,
    InvoiceLineCharge,
    InvoiceProfile,
    InvoiceTax,
    InvoiceTaxCategory,
    InvoiceValidationOptions,
} from './Types/invoice.types.ts'
import { exemptionCodes } from './vat-categories.ts'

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

/**
 * The rules about the parties and about the rate, and the one that keeps the
 * category O apart from the others, by what has the VAT.
 */
const taxRules = {
    line: ['02', '05', 'BR-O-12'],
    allowance: ['03', '06', 'BR-O-13'],
    charge: ['04', '07', 'BR-O-14'],
} as const

function categoryRule(category: InvoiceTaxCategory, number: string): string {
    return `BR-${category === 'K' ? 'IC' : category}-${number}`
}

/** The tax identifiers that a VAT category needs or excludes. */
function validateParties(
    { seller, buyer }: Invoice,
    category: InvoiceTaxCategory,
    rule: string,
    report: Report,
): void {
    if (category === 'O') {
        const message =
            'An invoice outside the scope of VAT (category O) must not have VAT identifiers'
        if (seller.vatId !== undefined) report(rule, 'seller.vatId', message)
        if (buyer.vatId !== undefined) report(rule, 'buyer.vatId', message)
        return
    }
    const isForeign = category === 'K' || category === 'G'
    if (seller.vatId === undefined && isForeign) {
        report(
            rule,
            'seller.vatId',
            `VAT category ${category} requires the VAT identifier of the seller`,
        )
    } else if (
        seller.vatId === undefined &&
        seller.taxRegistrationId === undefined
    ) {
        report(
            rule,
            'seller.vatId',
            'Specify a seller VAT or tax registration identifier',
        )
    }
    if (category === 'K' && buyer.vatId === undefined) {
        report(
            rule,
            'buyer.vatId',
            'An intra-community supply requires the VAT identifier of the buyer',
        )
    }
    if (
        category === 'AE' &&
        buyer.vatId === undefined &&
        buyer.legalRegistrationId === undefined
    ) {
        report(
            rule,
            'buyer.vatId',
            'Reverse charge requires a buyer VAT or legal registration identifier',
        )
    }
}

/** The check of the VAT of each line, allowance and charge of `invoice`. */
function taxValidator(invoice: Invoice, report: Report) {
    const entries = invoice.taxBreakdown.map(({ tax }) => tax)
    const isOutsideScope = entries.some(({ category }) => category === 'O')
    // One reason is enough for everything with the same VAT.
    const unexplainedRates = new Set(
        entries
            .filter((tax) => tax.category === 'E' && !hasExemptionReason(tax))
            .map(({ rate }) => rate),
    )
    return function validateTax(
        tax: InvoiceTax,
        path: string,
        origin: keyof typeof taxRules,
    ): void {
        const { category, rate } = tax
        const [parties, rateRule, combination] = taxRules[origin]
        const partyRule = categoryRule(category, parties)
        validateParties(invoice, category, partyRule, report)
        if (category !== 'O' && isOutsideScope) {
            report(
                combination,
                `${path}.category`,
                'VAT category O (outside the scope of VAT) excludes every other category in the same invoice',
            )
        }
        const isZero = rate === '0'
        if (category === 'S' ? isZero : !isZero) {
            const message =
                category === 'S'
                    ? 'Standard-rated VAT requires a positive rate'
                    : `VAT category ${category} requires a zero rate`
            report(categoryRule(category, rateRule), `${path}.rate`, message)
        }
        const isExplained = category !== 'E' || !unexplainedRates.has(rate)
        validateExemption(tax, isExplained, path, report)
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

function hasExemptionReason(tax: InvoiceTax): boolean {
    return (
        tax.exemptionReason !== undefined ||
        tax.exemptionReasonCode !== undefined
    )
}

/** The reason for an exemption; `isExplained` if the invoice has one for this VAT. */
function validateExemption(
    tax: InvoiceTax,
    isExplained: boolean,
    path: string,
    report: Report,
): void {
    switch (tax.category) {
        case 'E':
            if (!isExplained) {
                report(
                    'BR-E-10',
                    `${path}.exemptionReason`,
                    "Exempt VAT requires an exemption reason or reason code, such as tax: { category: 'exempt', exemptionReason: '…' }",
                )
            }
            break
        case 'AE':
        case 'K':
        case 'G':
        case 'O': {
            const code = exemptionCodes[tax.category]
            if (tax.exemptionReasonCode !== code) {
                report(
                    categoryRule(tax.category, '10'),
                    `${path}.exemptionReasonCode`,
                    `VAT category ${tax.category} requires the ${code} exemption reason code, which is the default`,
                )
            }
            break
        }
        case 'S':
        case 'Z':
            if (hasExemptionReason(tax)) {
                const field =
                    tax.exemptionReason === undefined
                        ? 'exemptionReasonCode'
                        : 'exemptionReason'
                report(
                    `BR-${tax.category}-10`,
                    `${path}.${field}`,
                    'This VAT category does not allow an exemption reason',
                )
            }
            break
    }
}

/** An intra-community supply says when the goods arrived in which country. */
function validateIntraCommunity(invoice: Invoice, report: Report): void {
    if (invoice.taxBreakdown.every(({ tax }) => tax.category !== 'K')) return
    if (
        invoice.deliveryDate === undefined &&
        invoice.invoicingPeriod === undefined
    ) {
        report(
            'BR-IC-11',
            'deliveryDate',
            'An intra-community supply requires the delivery date or an invoicing period',
        )
    }
    if (invoice.delivery?.address === undefined) {
        report(
            'BR-IC-12',
            'delivery.address',
            'An intra-community supply requires the delivery address with its country, even if it is the address of the buyer',
        )
    }
}

function validateXRechnung(invoice: Invoice, report: Report): void {
    // A credit note without a payment gets the code of an open one.
    if (invoice.payment === undefined && invoice.type !== 'credit-note') {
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
    const validateTax = taxValidator(invoice, report)
    for (const [index, { tax, charges }] of invoice.lines.entries()) {
        const path = `lines[${index}]`
        validateTax(tax, taxPath(tax, invoice.tax, path), 'line')
        validateChargeReasons(charges, 'BR-44', `${path}.charges`, report)
    }
    validateChargeReasons(invoice.charges, 'BR-38', 'charges', report)
    for (const [index, { tax }] of invoice.charges.entries()) {
        const path = taxPath(tax, invoice.tax, `charges[${index}]`)
        validateTax(tax, path, 'charge')
    }
    for (const [index, { tax }] of invoice.allowances.entries()) {
        const path = taxPath(tax, invoice.tax, `allowances[${index}]`)
        validateTax(tax, path, 'allowance')
    }
    validateIntraCommunity(invoice, report)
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
