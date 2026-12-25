// What the validation section says about the result of
// `validateXmlInvoice()`, and where in the view a finding's business terms
// are. Loads with the section, on demand.
import type {
    XmlInvoiceUnchecked,
    XmlInvoiceValidation,
    XmlInvoiceValidationReport,
} from '../../../invoice/Types/xml-invoice-validation.types.ts'
import type { ViewerText } from '../PdfViewer/Types/viewer-language.types.ts'
import { safeFileName } from '../PdfViewer/viewer-files.ts'
import { syntaxName } from './invoice-codes.ts'
import { sectionTitle } from './invoice-view-model.ts'
import type {
    InvoiceFindingGroup,
    InvoiceFindingTarget,
    InvoiceUncheckedPart,
    InvoiceValidationDetail,
    InvoiceValidationOutcome,
    InvoiceVerdict,
} from './Types/invoice-validation.types.ts'
import type {
    InvoiceSectionKey,
    InvoiceViewModel,
} from './Types/invoice-view.types.ts'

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
function isShown(view: InvoiceViewModel, section: InvoiceSectionKey) {
    return (
        view[section].length > 0 ||
        (section === 'payment' && view.paymentMeans.length > 0)
    )
}

/** The shown sections with the business terms of a finding, each once. */
export function findingTargets(
    text: ViewerText,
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
        title: sectionTitle(text, section),
        headingId: headingIds[section],
    }))
}

function counted(count: number, name: string) {
    return `${count.toLocaleString('en')} ${name}${count === 1 ? '' : 's'}`
}

/** The findings by severity, errors first; a severity without any is left out. */
export function findingGroups(
    text: ViewerText,
    report: XmlInvoiceValidationReport,
    view: InvoiceViewModel,
    headingIds: Readonly<Record<InvoiceSectionKey, string>>,
): InvoiceFindingGroup[] {
    const groups: InvoiceFindingGroup[] = []
    const severities = [
        ['error', text('errors', 'Errors')],
        ['warning', text('warnings', 'Warnings')],
    ] as const
    for (const [severity, title] of severities) {
        const findings = report.findings.flatMap((finding, key) => {
            const { line, column } = finding
            return finding.severity === severity
                ? [
                      {
                          key,
                          finding,
                          position: text(
                              'findingPosition',
                              `Line ${line}, column ${column}`,
                              line,
                              column,
                          ),
                          targets: findingTargets(
                              text,
                              finding.fields,
                              view,
                              headingIds,
                          ),
                      },
                  ]
                : []
        })
        if (findings.length > 0)
            groups.push({
                severity,
                title: `${title} (${findings.length.toLocaleString(text.locale)})`,
                // Warnings wait behind the errors of an invalid invoice.
                isOpen: groups.length === 0,
                findings,
            })
    }
    return groups
}

/** The name of a report: after the PDF or else the XML, as JSON. */
export function reportNameOf(name: string): string {
    return `${safeFileName(name.replace(/\.(?:pdf|xml)$/i, '')) || 'document'}-validation.json`
}

/** The verdict and the sentence that states it. */
export function validationVerdict(
    text: ViewerText,
    validation: InvoiceValidationOutcome,
): {
    readonly verdict: InvoiceVerdict
    readonly summary: string
} {
    if (validation.status !== 'ready')
        return validation.status === 'validating'
            ? {
                  verdict: 'validating',
                  summary: text('validating', 'Validating the invoice…'),
              }
            : {
                  verdict: 'failed',
                  summary: text(
                      'validationFailed',
                      'Could not validate the invoice.',
                  ),
              }
    const { result } = validation
    if (result.status === 'not-validatable')
        return {
            verdict: 'not-validatable',
            summary: text(
                'notValidatable',
                `Not validatable. ${result.message}`,
                result.profile,
            ),
        }
    if (result.status !== 'valid' && result.status !== 'invalid')
        // The reader read the XML, so the validation reads it as well.
        return {
            verdict: 'failed',
            summary: text(
                'validationUnreadable',
                'The validation could not read the XML.',
            ),
        }
    const errors = result.findings.filter(
        ({ severity }) => severity === 'error',
    ).length
    const warnings = result.findings.length - errors
    if (result.status === 'invalid')
        return {
            verdict: 'invalid',
            summary: text(
                'invalid',
                `Invalid: ${[
                    counted(errors, 'error'),
                    ...(warnings > 0 ? [counted(warnings, 'warning')] : []),
                ].join(', ')}.`,
                errors,
                warnings,
            ),
        }
    return warnings > 0
        ? {
              verdict: 'warnings',
              summary: text(
                  'validWithWarnings',
                  `Valid with ${counted(warnings, 'warning')}.`,
                  warnings,
              ),
          }
        : {
              verdict: 'valid',
              summary: text('valid', 'Valid: no errors or warnings.'),
          }
}

/** The profile, syntax and rules of a result that names them. */
export function validationDetails(
    text: ViewerText,
    result: XmlInvoiceValidation,
): InvoiceValidationDetail[] {
    if (!('syntax' in result)) return []
    const details = [
        {
            label: text('profile', 'Profile'),
            value:
                result.profile ??
                (result.specificationId || text('unknownProfile', 'Unknown')),
        },
        {
            label: text('syntax', 'Syntax'),
            value: syntaxName(text, result.syntax),
        },
    ]
    // Rules of XRechnung apply on top of those of EN 16931.
    if (result.status !== 'not-validatable')
        details.push({
            label: text('rules', 'Rules'),
            value:
                result.rules === 'EN 16931'
                    ? result.rules
                    : `EN 16931 ${text('and', 'and')} ${result.rules}`,
        })
    return details
}

/**
 * What the validation did not check: in the language of the viewer by its
 * code, or else the English sentence of the validation.
 */
export function uncheckedPart(
    { language }: ViewerText,
    { code, message }: XmlInvoiceUnchecked,
): InvoiceUncheckedPart {
    const own = language.uncheckedParts?.[code]
    if (own === undefined) return { message, isEnglish: true }
    // The sentence of the validation ends in the names of the elements.
    const elements =
        code === 'newer-elements' ? message.slice(message.indexOf(':')) : ''
    return { message: own + elements, isEnglish: false }
}
