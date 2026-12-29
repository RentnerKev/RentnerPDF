// Reads the input of an invoice. Each function reports what is wrong and goes
// on, so that `createInvoice()` can name every mistake at once: an object that
// is none comes back as undefined, a wrong value as a placeholder that no
// invoice gets.
import { inputCountry } from './codes.ts'
import { reportUnknownFields } from './fields.ts'
import { checkIban } from './iban.ts'
import { expected } from './issues.ts'
import type { InputKind } from './Types/fields.types.ts'
import type {
    Invoice,
    InvoiceAddress,
    InvoiceContact,
    InvoiceElectronicAddress,
    InvoicePartyInput,
    InvoicePaymentInput,
} from './Types/invoice.types.ts'
import type { ReportMistake } from './Types/issue.types.ts'

const xmlCharacters =
    /^[\t\n\r\u0020-\uD7FF\uE000-\uFFFD\u{10000}-\u{10FFFF}]+$/u

/** The object at `path`, whose unknown fields are mistakes. */
export function inputObject<T>(
    value: T,
    kind: InputKind,
    path: string,
    report: ReportMistake,
): T | undefined {
    if (value !== null && typeof value === 'object' && !Array.isArray(value)) {
        reportUnknownFields(value, kind, path, report)
        return value
    }
    report(path, expected('an object', value))
    return undefined
}

export function inputArray<T>(
    value: readonly T[],
    path: string,
    report: ReportMistake,
): readonly T[] | undefined {
    if (Array.isArray(value)) return Array.from(value)
    report(path, expected('an array', value))
    return undefined
}

export function inputText(
    value: unknown,
    path: string,
    report: ReportMistake,
): string {
    if (typeof value !== 'string' || value.trim() === '') {
        report(path, expected('text', value))
        return ''
    }
    if (!xmlCharacters.test(value)) {
        report(
            path,
            'Expected text without characters that XML does not allow, such as control characters',
        )
    }
    return value
}

export function optionalText(
    value: unknown,
    path: string,
    report: ReportMistake,
): string | undefined {
    return value === undefined ? undefined : inputText(value, path, report)
}

export function inputDate(
    value: unknown,
    path: string,
    report: ReportMistake,
): string {
    if (typeof value === 'string' && /^\d{4}-\d{2}-\d{2}$/u.test(value)) {
        const parsed = new Date(`${value}T00:00:00.000Z`)
        if (
            !value.startsWith('0000-') &&
            !Number.isNaN(parsed.getTime()) &&
            parsed.toISOString().slice(0, 10) === value
        ) {
            return value
        }
    }
    report(
        path,
        expected(
            'a calendar date in YYYY-MM-DD format, such as "2026-12-01"',
            value,
            value instanceof Date
                ? 'Its day depends on the time zone, so write the day as text'
                : '',
        ),
    )
    return ''
}

export function optionalDate(
    value: unknown,
    path: string,
    report: ReportMistake,
): string | undefined {
    return value === undefined ? undefined : inputDate(value, path, report)
}

export function invoiceAddress(
    value: InvoiceAddress,
    path: string,
    report: ReportMistake,
): InvoiceAddress | undefined {
    const address = inputObject(value, 'address', path, report)
    if (address === undefined) return undefined
    return Object.freeze({
        line1: optionalText(address.line1, `${path}.line1`, report),
        line2: optionalText(address.line2, `${path}.line2`, report),
        city: inputText(address.city, `${path}.city`, report),
        postalCode: inputText(address.postalCode, `${path}.postalCode`, report),
        countryCode: inputCountry(
            address.countryCode,
            `${path}.countryCode`,
            report,
        ),
    })
}

function electronicAddress(
    value: InvoiceElectronicAddress | undefined,
    path: string,
    report: ReportMistake,
): InvoiceElectronicAddress | undefined {
    if (value === undefined) return undefined
    const address = inputObject(value, 'electronicAddress', path, report)
    if (address === undefined) return undefined
    return Object.freeze({
        id: inputText(address.id, `${path}.id`, report),
        scheme: inputText(address.scheme, `${path}.scheme`, report),
    })
}

function invoiceContact(
    value: InvoiceContact | undefined,
    path: string,
    report: ReportMistake,
): InvoiceContact | undefined {
    if (value === undefined) return undefined
    const contact = inputObject(value, 'contact', path, report)
    if (contact === undefined) return undefined
    return Object.freeze({
        name: inputText(contact.name, `${path}.name`, report),
        telephone: inputText(contact.telephone, `${path}.telephone`, report),
        email: inputText(contact.email, `${path}.email`, report),
    })
}

export function invoiceParty(
    value: InvoicePartyInput,
    role: 'seller' | 'buyer',
    report: ReportMistake,
): InvoicePartyInput | undefined {
    const party = inputObject(value, 'party', role, report)
    if (party === undefined) return undefined
    const taxRegistrationId = optionalText(
        party.taxRegistrationId,
        `${role}.taxRegistrationId`,
        report,
    )
    if (role === 'buyer' && taxRegistrationId !== undefined) {
        report(
            'buyer.taxRegistrationId',
            'Only the seller can have a tax registration identifier',
        )
    }
    const id = optionalText(party.id, `${role}.id`, report)
    const name = inputText(party.name, `${role}.name`, report)
    const address = invoiceAddress(party.address, `${role}.address`, report)
    const others = {
        vatId: optionalText(party.vatId, `${role}.vatId`, report),
        taxRegistrationId,
        legalRegistrationId: optionalText(
            party.legalRegistrationId,
            `${role}.legalRegistrationId`,
            report,
        ),
        electronicAddress: electronicAddress(
            party.electronicAddress,
            `${role}.electronicAddress`,
            report,
        ),
        contact: invoiceContact(party.contact, `${role}.contact`, report),
    }
    return address && Object.freeze({ id, name, address, ...others })
}

export function invoicePayment(
    value: InvoicePaymentInput | undefined,
    report: ReportMistake,
): Invoice['payment'] {
    if (value === undefined) return undefined
    const payment = inputObject(value, 'payment', 'payment', report)
    if (payment === undefined) return undefined
    const { meansCode = '58' } = payment
    if (meansCode !== '30' && meansCode !== '58') {
        report(
            'payment.meansCode',
            expected('credit transfer code "30" or "58"', meansCode),
        )
    }
    const iban = inputText(payment.iban, 'payment.iban', report).replace(
        /\s/gu,
        '',
    )
    if (iban !== '') checkIban(iban, 'payment.iban', report)
    return Object.freeze({
        meansCode,
        iban,
        accountName: optionalText(
            payment.accountName,
            'payment.accountName',
            report,
        ),
        bic: optionalText(payment.bic, 'payment.bic', report),
        reference: optionalText(payment.reference, 'payment.reference', report),
    })
}
