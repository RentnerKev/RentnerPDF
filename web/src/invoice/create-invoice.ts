import type { DocumentAttributes } from '../components/Types/props.types.ts'
import { decimalAmount, readDecimal, roundDecimal } from './decimal.ts'
import { invoiceDocumentAttributes } from './document-attributes.ts'
import { invoiceDocument } from './document-symbol.ts'
import {
    inputArray,
    inputCode,
    inputDate,
    inputObject,
    inputText,
    invoiceParty,
    invoicePayment,
    optionalText,
} from './input.ts'
import { registerInvoice } from './profile-cache.ts'
import type { InvoiceXmlCheck } from './Types/generated-xml.types.ts'
import type {
    Invoice,
    InvoiceAllowance,
    InvoiceInput,
    InvoiceLine,
    InvoiceLineInput,
    InvoiceProfile,
    InvoiceTax,
    InvoiceTaxSubtotal,
} from './Types/invoice.types.ts'
import type { PreparedInvoiceDocument } from './Types/presentation.types.ts'
import { invoiceError } from './validation.ts'

/**
 * The document method of every invoice. One shared function keeps equal
 * invoices equal for `sameDocument`, so `usePdf` does not render them again.
 */
function documentAttributes(
    this: Invoice,
    attributes: DocumentAttributes,
    profile: InvoiceProfile,
    sync = true,
    validate?: InvoiceXmlCheck['validate'],
    signal?: AbortSignal,
): PreparedInvoiceDocument {
    return invoiceDocumentAttributes(this, attributes, profile, {
        sync,
        validate,
        signal,
    })
}

interface TaxGroup {
    tax: InvoiceTax
    taxableCents: bigint
}

function invoiceTax(value: InvoiceTax, path: string): InvoiceTax {
    const tax = inputObject(value, path)
    const category = tax.category
    if (
        category !== 'S' &&
        category !== 'Z' &&
        category !== 'E' &&
        category !== 'AE'
    ) {
        throw invoiceError(
            'INVOICE_INPUT',
            `${path}.category`,
            'Expected VAT category S, Z, E or AE',
        )
    }
    const reasonCode = optionalText(
        tax.exemptionReasonCode,
        `${path}.exemptionReasonCode`,
    )
    return Object.freeze({
        category,
        rate: readDecimal(tax.rate, `${path}.rate`).text,
        exemptionReason: optionalText(
            tax.exemptionReason,
            `${path}.exemptionReason`,
        ),
        exemptionReasonCode:
            reasonCode ?? (category === 'AE' ? 'VATEX-EU-AE' : undefined),
    })
}

/** Combine reasons from lines and allowances sharing the same VAT breakdown. */
function combineTax(
    group: InvoiceTax,
    tax: InvoiceTax,
    path: string,
): InvoiceTax {
    const { exemptionReason, exemptionReasonCode } = tax
    if (
        exemptionReason !== undefined &&
        group.exemptionReason !== undefined &&
        exemptionReason !== group.exemptionReason
    ) {
        throw invoiceError(
            'INVOICE_INPUT',
            `${path}.exemptionReason`,
            'Use one exemption reason per VAT breakdown',
        )
    }
    if (
        exemptionReasonCode !== undefined &&
        group.exemptionReasonCode !== undefined &&
        exemptionReasonCode !== group.exemptionReasonCode
    ) {
        throw invoiceError(
            'INVOICE_INPUT',
            `${path}.exemptionReasonCode`,
            'Use one exemption reason code per VAT breakdown',
        )
    }
    if (exemptionReason === undefined && exemptionReasonCode === undefined)
        return group
    return Object.freeze({
        ...group,
        exemptionReason: group.exemptionReason ?? exemptionReason,
        exemptionReasonCode: group.exemptionReasonCode ?? exemptionReasonCode,
    })
}

/** The VAT breakdown group of a tax: its category and rate. */
function taxGroupKey(tax: InvoiceTax): string {
    return `${tax.category}/${tax.rate}`
}

function addToGroup(
    groups: Map<string, TaxGroup>,
    tax: InvoiceTax,
    cents: bigint,
    path: string,
): void {
    const key = taxGroupKey(tax)
    const group = groups.get(key)
    if (group === undefined) {
        groups.set(key, { tax, taxableCents: cents })
        return
    }
    group.tax = combineTax(group.tax, tax, path)
    group.taxableCents += cents
}

function readLine(
    value: InvoiceLineInput,
    index: number,
): { line: InvoiceLine; cents: bigint } {
    const path = `lines[${index}]`
    const line = inputObject(value, path)
    const quantity = readDecimal(line.quantity, `${path}.quantity`)
    if (quantity.units === 0n) {
        throw invoiceError(
            'INVOICE_INPUT',
            `${path}.quantity`,
            'Expected a positive quantity',
        )
    }
    const price = readDecimal(line.unitPrice, `${path}.unitPrice`)
    const cents = roundDecimal(
        quantity.units * price.units * 100n,
        quantity.divisor * price.divisor,
    )
    return {
        cents,
        line: Object.freeze({
            id: optionalText(line.id, `${path}.id`) ?? String(index + 1),
            name: inputText(line.name, `${path}.name`),
            quantity: quantity.text,
            unitCode: inputCode(
                line.unitCode,
                `${path}.unitCode`,
                /^[A-Z0-9]{1,3}$/u,
            ),
            unitPrice: price.text,
            netAmount: decimalAmount(cents),
            tax: invoiceTax(line.tax, `${path}.tax`),
        }),
    }
}

function readAllowance(
    value: InvoiceAllowance,
    index: number,
): { allowance: InvoiceAllowance; cents: bigint } {
    const path = `allowances[${index}]`
    const allowance = inputObject(value, path)
    const amount = readDecimal(allowance.amount, `${path}.amount`, 2)
    const cents = (amount.units * 100n) / amount.divisor
    return {
        cents,
        allowance: Object.freeze({
            amount: decimalAmount(cents),
            tax: invoiceTax(allowance.tax, `${path}.tax`),
            reason: optionalText(allowance.reason, `${path}.reason`),
            reasonCode: optionalText(
                allowance.reasonCode,
                `${path}.reasonCode`,
            ),
        }),
    }
}

/**
 * @experimental Creates an immutable invoice. Line and VAT amounts are
 * rounded to two decimal places once and shared by every output.
 */
export function createInvoice(source: InvoiceInput): Invoice {
    const input = inputObject(source, 'invoice')
    const number = inputText(input.number, 'number')
    const issueDate = inputDate(input.issueDate, 'issueDate')
    const dueDate =
        input.dueDate === undefined
            ? undefined
            : inputDate(input.dueDate, 'dueDate')
    const deliveryDate =
        input.deliveryDate === undefined
            ? undefined
            : inputDate(input.deliveryDate, 'deliveryDate')
    const currency = inputCode(input.currency, 'currency', /^[A-Z]{3}$/u)
    const type = input.type === undefined ? 'invoice' : input.type
    if (type !== 'invoice' && type !== 'credit-note') {
        throw invoiceError(
            'INVOICE_INPUT',
            'type',
            'Expected invoice or credit-note',
        )
    }
    const seller = invoiceParty(input.seller, 'seller')
    const buyer = invoiceParty(input.buyer, 'buyer')
    const payment =
        input.payment === undefined ? undefined : invoicePayment(input.payment)

    const groups = new Map<string, TaxGroup>()
    const lineIds = new Set<string>()
    let lineNetAmount = 0n
    const lines = inputArray(input.lines, 'lines').map((value, index) => {
        const { line, cents } = readLine(value, index)
        if (lineIds.has(line.id)) {
            throw invoiceError(
                'INVOICE_INPUT',
                `lines[${index}].id`,
                'Invoice line identifiers must be unique',
            )
        }
        lineIds.add(line.id)
        addToGroup(groups, line.tax, cents, `lines[${index}].tax`)
        lineNetAmount += cents
        return line
    })
    if (lines.length === 0) {
        throw invoiceError(
            'BR-16',
            'lines',
            'An invoice must have at least one line',
        )
    }

    let allowanceTotal = 0n
    const allowances = (
        input.allowances === undefined
            ? []
            : inputArray(input.allowances, 'allowances')
    ).map((value, index) => {
        const { allowance, cents } = readAllowance(value, index)
        const key = taxGroupKey(allowance.tax)
        if ((groups.get(key)?.taxableCents ?? 0n) < cents) {
            throw invoiceError(
                'INVOICE_INPUT',
                `allowances[${index}].amount`,
                'Allowance exceeds the net amount in its VAT breakdown',
            )
        }
        addToGroup(groups, allowance.tax, -cents, `allowances[${index}].tax`)
        allowanceTotal += cents
        return allowance
    })

    let taxTotal = 0n
    const taxBreakdown: InvoiceTaxSubtotal[] = []
    for (const { tax, taxableCents } of groups.values()) {
        const rate = readDecimal(tax.rate, 'taxBreakdown.tax.rate')
        const cents = roundDecimal(
            taxableCents * rate.units,
            100n * rate.divisor,
        )
        taxTotal += cents
        taxBreakdown.push(
            Object.freeze({
                tax,
                taxableAmount: decimalAmount(taxableCents),
                taxAmount: decimalAmount(cents),
            }),
        )
    }

    const taxExclusive = lineNetAmount - allowanceTotal
    const taxInclusive = decimalAmount(taxExclusive + taxTotal)
    const invoice: Invoice = {
        [invoiceDocument]: documentAttributes,
        number,
        issueDate,
        dueDate,
        deliveryDate,
        currency,
        type,
        seller,
        buyer,
        buyerReference: optionalText(input.buyerReference, 'buyerReference'),
        lines: Object.freeze(lines),
        allowances: Object.freeze(allowances),
        payment,
        paymentTerms: optionalText(input.paymentTerms, 'paymentTerms'),
        notes: Object.freeze(
            (input.notes === undefined
                ? []
                : inputArray(input.notes, 'notes')
            ).map((note, index) => inputText(note, `notes[${index}]`)),
        ),
        taxBreakdown: Object.freeze(taxBreakdown),
        totals: Object.freeze({
            lineNetAmount: decimalAmount(lineNetAmount),
            allowanceTotal: decimalAmount(allowanceTotal),
            taxExclusive: decimalAmount(taxExclusive),
            taxTotal: decimalAmount(taxTotal),
            taxInclusive,
            payableAmount: taxInclusive,
        }),
    }
    Object.defineProperty(invoice, invoiceDocument, { enumerable: false })
    Object.freeze(invoice)
    registerInvoice(invoice)
    return invoice
}
