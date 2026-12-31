// How the mistakes of an invoice become one error, and what their messages
// have in common.
import { RentnerPdfError } from '../engine/errors.ts'
import type { InvoiceError } from './Types/invoice-error.types.ts'
import type { InvoiceIssue } from './Types/invoice.types.ts'

/** The rule of a mistake that breaks none of EN 16931. */
export const inputRule = 'INVOICE_INPUT'

/** The mistakes in a message; `issues` of the error has all of them. */
const shownIssues = 20

/** Characters of a wrong value in a message. */
const shownCharacters = 40

/** Stands in for a mistake that nothing has named. */
const noInvoice: InvoiceIssue = {
    rule: inputRule,
    path: 'invoice',
    message: 'Expected an invoice',
}

/** The message of a mistake with its rule, for example `… [BR-DE-15]`. */
function issueText({ rule, message }: InvoiceIssue): string {
    return rule === inputRule ? message : `${message} [${rule}]`
}

/** The lines about the mistakes after the first one. */
function furtherIssues(issues: readonly InvoiceIssue[]): string | undefined {
    if (issues.length === 0) return undefined
    const lines = issues
        .slice(0, shownIssues - 1)
        .map((issue) => `- ${issueText(issue)} (at ${issue.path})`)
    if (issues.length > lines.length)
        lines.push(`- ${issues.length - lines.length} more in error.issues`)
    const title =
        issues.length === 1
            ? '1 more mistake'
            : `${issues.length} more mistakes`
    return [`${title}:`, ...lines].join('\n')
}

/**
 * One `INVOICE_INVALID` error for every mistake. Its path and `details.rule`
 * are those of the first one, and `issues` lists all of them.
 */
export function invoiceErrors(
    issues: readonly InvoiceIssue[],
    details?: Readonly<Record<string, string>>,
): InvoiceError {
    const [first = noInvoice, ...further] = issues
    return new RentnerPdfError(
        'INVOICE_INVALID',
        issueText(first),
        first.path,
        {
            more: furtherIssues(further),
            details: {
                rule: first.rule,
                ...details,
                issues: JSON.stringify([first, ...further]),
            },
        },
    ) as InvoiceError
}

export function invoiceError(
    rule: string,
    path: string,
    message: string,
): InvoiceError {
    return invoiceErrors([{ rule, path, message }])
}

/** What a wrong value is, for a message: its text, or else its kind. */
function received(value: unknown): string {
    if (value === undefined) return 'it is missing'
    if (typeof value === 'string') {
        const shown =
            value.length > shownCharacters
                ? `${value.slice(0, shownCharacters)}…`
                : value
        return `got ${JSON.stringify(shown)}`
    }
    if (value === null || typeof value === 'number') return `got ${value}`
    if (value instanceof Date) return 'got a Date'
    if (Array.isArray(value)) return 'got an array'
    return typeof value === 'object' ? 'got an object' : `got a ${typeof value}`
}

/** The message about a value that is not what `what` describes. */
export function expected(what: string, value: unknown, hint = ''): string {
    return `Expected ${what}, but ${received(value)}${hint && `. ${hint}`}`
}
