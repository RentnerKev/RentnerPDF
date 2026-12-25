import type {
    Invoice,
    InvoiceAddress,
    InvoiceContact,
    InvoiceElectronicAddress,
    InvoicePartyInput,
    InvoicePaymentInput,
} from './Types/invoice.types.ts'
import { invoiceError } from './validation.ts'

const xmlCharacters =
    /^[\t\n\r\u0020-\uD7FF\uE000-\uFFFD\u{10000}-\u{10FFFF}]+$/u

export function inputObject<T>(value: T, path: string): T {
    if (value === null || typeof value !== 'object' || Array.isArray(value)) {
        throw invoiceError('INVOICE_INPUT', path, 'Expected an object')
    }
    return value
}

export function inputArray<T>(value: readonly T[], path: string): readonly T[] {
    if (!Array.isArray(value)) {
        throw invoiceError('INVOICE_INPUT', path, 'Expected an array')
    }
    return Array.from(value)
}

export function inputText(value: unknown, path: string): string {
    if (
        typeof value !== 'string' ||
        value.trim() === '' ||
        !xmlCharacters.test(value)
    ) {
        throw invoiceError(
            'INVOICE_INPUT',
            path,
            'Expected non-empty XML-safe text',
        )
    }
    return value
}

export function optionalText(value: unknown, path: string): string | undefined {
    return value === undefined ? undefined : inputText(value, path)
}

export function inputDate(value: unknown, path: string): string {
    const date = inputText(value, path)
    const parsed = new Date(`${date}T00:00:00.000Z`)
    if (
        !/^\d{4}-\d{2}-\d{2}$/u.test(date) ||
        date.startsWith('0000-') ||
        Number.isNaN(parsed.getTime()) ||
        parsed.toISOString().slice(0, 10) !== date
    ) {
        throw invoiceError(
            'INVOICE_INPUT',
            path,
            'Expected a calendar date in YYYY-MM-DD format',
        )
    }
    return date
}

export function inputCode(
    value: unknown,
    path: string,
    pattern: RegExp,
): string {
    const code = inputText(value, path)
    if (!pattern.test(code)) {
        throw invoiceError('INVOICE_INPUT', path, 'Invalid code')
    }
    return code
}

function invoiceAddress(value: InvoiceAddress, path: string): InvoiceAddress {
    const address = inputObject(value, path)
    return Object.freeze({
        line1: optionalText(address.line1, `${path}.line1`),
        line2: optionalText(address.line2, `${path}.line2`),
        city: inputText(address.city, `${path}.city`),
        postalCode: inputText(address.postalCode, `${path}.postalCode`),
        countryCode: inputCode(
            address.countryCode,
            `${path}.countryCode`,
            /^[A-Z]{2}$/u,
        ),
    })
}

function electronicAddress(
    value: InvoiceElectronicAddress,
    path: string,
): InvoiceElectronicAddress {
    const address = inputObject(value, path)
    return Object.freeze({
        id: inputText(address.id, `${path}.id`),
        scheme: inputText(address.scheme, `${path}.scheme`),
    })
}

function invoiceContact(value: InvoiceContact, path: string): InvoiceContact {
    const contact = inputObject(value, path)
    return Object.freeze({
        name: inputText(contact.name, `${path}.name`),
        telephone: inputText(contact.telephone, `${path}.telephone`),
        email: inputText(contact.email, `${path}.email`),
    })
}

export function invoiceParty(
    value: InvoicePartyInput,
    role: 'seller' | 'buyer',
): InvoicePartyInput {
    const party = inputObject(value, role)
    const taxRegistrationId = optionalText(
        party.taxRegistrationId,
        `${role}.taxRegistrationId`,
    )
    if (role === 'buyer' && taxRegistrationId !== undefined) {
        throw invoiceError(
            'INVOICE_INPUT',
            'buyer.taxRegistrationId',
            'Only the seller can have a tax registration identifier',
        )
    }
    return Object.freeze({
        id: optionalText(party.id, `${role}.id`),
        name: inputText(party.name, `${role}.name`),
        address: invoiceAddress(party.address, `${role}.address`),
        vatId: optionalText(party.vatId, `${role}.vatId`),
        taxRegistrationId,
        legalRegistrationId: optionalText(
            party.legalRegistrationId,
            `${role}.legalRegistrationId`,
        ),
        electronicAddress:
            party.electronicAddress === undefined
                ? undefined
                : electronicAddress(
                      party.electronicAddress,
                      `${role}.electronicAddress`,
                  ),
        contact:
            party.contact === undefined
                ? undefined
                : invoiceContact(party.contact, `${role}.contact`),
    })
}

export function invoicePayment(
    value: InvoicePaymentInput,
): NonNullable<Invoice['payment']> {
    const payment = inputObject(value, 'payment')
    const meansCode = payment.meansCode
    if (meansCode !== undefined && meansCode !== '30' && meansCode !== '58') {
        throw invoiceError(
            'INVOICE_INPUT',
            'payment.meansCode',
            'Expected credit transfer code 30 or 58',
        )
    }
    return Object.freeze({
        meansCode: meansCode ?? '58',
        iban: inputText(payment.iban, 'payment.iban').replace(/\s/gu, ''),
        accountName: optionalText(payment.accountName, 'payment.accountName'),
        bic: optionalText(payment.bic, 'payment.bic'),
        reference: optionalText(payment.reference, 'payment.reference'),
    })
}
