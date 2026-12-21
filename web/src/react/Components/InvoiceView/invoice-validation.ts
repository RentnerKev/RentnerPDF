// What the validation section says about the result of
// `validateXmlInvoice()`, and where in the view a finding's business terms
// are. Loads with the section, on demand.
import type {
    XmlInvoiceValidation,
    XmlInvoiceValidationReport,
} from '../../../invoice/Types/xml-invoice-validation.ts'
import { safeFileName } from '../../viewer-files.ts'
import { syntaxNames } from './invoice-view-model.ts'
import type {
    InvoiceFindingGroup,
    InvoiceFindingTarget,
    InvoiceValidationDetail,
    InvoiceValidationOutcome,
    InvoiceVerdict,
} from './Types/invoice-validation.ts'
import type {
    InvoiceSectionKey,
    InvoiceViewModel,
} from './Types/invoice-view.ts'

/**
 * The sections of the view by the business terms (BT) and groups (BG) of
 * EN 16931 that they show: each entry covers the numbers up to its own,
 * from the end of the previous one.
 */
const termSections: readonly (readonly [number, InvoiceSectionKey])[] = [
    [8, 'document'],
    [9, 'payment'],
    [19, 'references'],
    [20, 'payment'],
    [22, 'notes'],
    [24, 'document'],
    [26, 'references'],
    [69, 'parties'],
    [72, 'delivery'],
    [74, 'document'],
    [80, 'delivery'],
    [91, 'payment'],
    [105, 'allowanceCharges'],
    [115, 'totals'],
    [121, 'taxBreakdown'],
    [125, 'references'],
    [161, 'lines'],
    [164, 'parties'],
    [165, 'delivery'],
]

const groupSections: readonly (readonly [number, InvoiceSectionKey])[] = [
    [1, 'notes'],
    [2, 'document'],
    [3, 'references'],
    [12, 'parties'],
    [13, 'delivery'],
    [14, 'document'],
    [15, 'delivery'],
    [19, 'payment'],
    [21, 'allowanceCharges'],
    [22, 'totals'],
    [23, 'taxBreakdown'],
    [24, 'references'],
    [32, 'lines'],
]

const sectionTitles: Readonly<Record<InvoiceSectionKey, string>> = {
    document: 'Document',
    parties: 'Parties',
    delivery: 'Delivery',
    references: 'References',
    lines: 'Line items',
    allowanceCharges: 'Allowances and charges',
    taxBreakdown: 'VAT breakdown',
    totals: 'Totals',
    payment: 'Payment',
    notes: 'Notes',
}

/**
 * The section of the view that shows a business term such as `BT-106`, a
 * part of one such as `BT-157-1`, or a group such as `BG-25`; undefined for
 * other names.
 */
export function sectionOfTerm(term: string): InvoiceSectionKey | undefined {
    const [, kind, number] = /^B([GT])-(\d+)(?:-\d+)?$/.exec(term) ?? []
    if (number === undefined) return undefined
    const value = Number(number)
    return (kind === 'T' ? termSections : groupSections).find(
        ([last]) => value <= last,
    )?.[1]
}

/** Whether the view shows a section, as `InvoiceView` decides it. */
const isShown = (view: InvoiceViewModel, section: InvoiceSectionKey) =>
    view[section].length > 0 ||
    (section === 'payment' && view.paymentMeans.length > 0)

/** The shown sections with the business terms of a finding, each once. */
export function findingTargets(
    fields: readonly string[],
    view: InvoiceViewModel,
    headingIds: Readonly<Record<InvoiceSectionKey, string>>,
): InvoiceFindingTarget[] {
    const sections = new Set<InvoiceSectionKey>()
    for (const field of fields) {
        const section = sectionOfTerm(field)
        if (section !== undefined && isShown(view, section))
            sections.add(section)
    }
    return [...sections].map((section) => ({
        title: sectionTitles[section],
        headingId: headingIds[section],
    }))
}

const counted = (count: number, name: string) =>
    `${count.toLocaleString('en')} ${name}${count === 1 ? '' : 's'}`

const severities = [
    ['error', 'Errors'],
    ['warning', 'Warnings'],
] as const

/** The findings by severity, errors first; a severity without any is left out. */
export function findingGroups(
    report: XmlInvoiceValidationReport,
    view: InvoiceViewModel,
    headingIds: Readonly<Record<InvoiceSectionKey, string>>,
): InvoiceFindingGroup[] {
    const groups: InvoiceFindingGroup[] = []
    for (const [severity, title] of severities) {
        const findings = report.findings.flatMap((finding, key) =>
            finding.severity === severity
                ? [
                      {
                          key,
                          finding,
                          position: `Line ${finding.line}, column ${finding.column}`,
                          targets: findingTargets(
                              finding.fields,
                              view,
                              headingIds,
                          ),
                      },
                  ]
                : [],
        )
        if (findings.length > 0)
            groups.push({
                severity,
                title: `${title} (${findings.length.toLocaleString('en')})`,
                // Warnings wait behind the errors of an invalid invoice.
                isOpen: groups.length === 0,
                findings,
            })
    }
    return groups
}

/** The verdict and the sentence that states it. */
/** The name of a report: after the PDF or else the XML, as JSON. */
export const reportNameOf = (name: string): string =>
    `${safeFileName(name.replace(/\.(?:pdf|xml)$/i, '')) || 'document'}-validation.json`

export function validationVerdict(validation: InvoiceValidationOutcome): {
    readonly verdict: InvoiceVerdict
    readonly summary: string
} {
    if (validation.status !== 'ready')
        return validation.status === 'validating'
            ? { verdict: 'validating', summary: 'Validating the invoice…' }
            : { verdict: 'failed', summary: 'Could not validate the invoice.' }
    const { result } = validation
    if (result.status === 'not-validatable')
        return {
            verdict: 'not-validatable',
            summary: `Not validatable. ${result.message}`,
        }
    if (result.status !== 'valid' && result.status !== 'invalid')
        // The reader read the XML, so the validation reads it as well.
        return {
            verdict: 'failed',
            summary: 'The validation could not read the XML.',
        }
    const errors = result.findings.filter(
        ({ severity }) => severity === 'error',
    ).length
    const warnings = result.findings.length - errors
    if (result.status === 'invalid')
        return {
            verdict: 'invalid',
            summary: `Invalid: ${[
                counted(errors, 'error'),
                ...(warnings > 0 ? [counted(warnings, 'warning')] : []),
            ].join(', ')}.`,
        }
    return warnings > 0
        ? {
              verdict: 'warnings',
              summary: `Valid with ${counted(warnings, 'warning')}.`,
          }
        : { verdict: 'valid', summary: 'Valid: no errors or warnings.' }
}

/** The profile, syntax and rules of a result that names them. */
export function validationDetails(
    result: XmlInvoiceValidation,
): InvoiceValidationDetail[] {
    if (!('syntax' in result)) return []
    const details = [
        {
            label: 'Profile',
            value: result.profile ?? (result.specificationId || 'Unknown'),
        },
        { label: 'Syntax', value: syntaxNames[result.syntax] },
    ]
    // Rules of XRechnung apply on top of those of EN 16931.
    if (result.status !== 'not-validatable')
        details.push({
            label: 'Rules',
            value:
                result.rules === 'EN 16931'
                    ? result.rules
                    : `EN 16931 and ${result.rules}`,
        })
    return details
}
