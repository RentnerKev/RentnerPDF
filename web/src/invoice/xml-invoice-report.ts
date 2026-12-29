import { packageVersion } from '../package-version.ts'
import { sha256Hex } from './sha256.ts'
import type {
    XmlInvoiceReport,
    XmlInvoiceReportOptions,
} from './Types/xml-invoice-report.types.ts'
import type { XmlInvoiceSource } from './Types/xml-invoice.types.ts'
import type {
    XmlInvoiceRuleSet,
    XmlInvoiceValidation,
} from './Types/xml-invoice-validation.types.ts'
import { xmlInvoiceBytes } from './xml-invoice-source.ts'

/**
 * What a validation is and is not. The viewer shows the same sentences
 * above its result.
 */
export const validationNote =
    'A technical check of the XML against the rules of EN 16931 and, for XRechnung, of XRechnung 3.0.2. It is not a legal or tax assessment of the invoice.'

/**
 * The references that the rules follow and that CI compares the validation
 * with; a test keeps them in step with the validators it pins. The XRechnung
 * configuration brings the CEN validation artefacts 1.3.16.
 */
export const ruleReferences: Readonly<
    Record<'EN 16931' | 'XRechnung 3.0.2', string>
> = {
    'EN 16931': 'KoSIT Validator 1.6.3, CEN validation artefacts 1.3.17',
    'XRechnung 3.0.2':
        'KoSIT Validator 1.6.3, XRechnung configuration 3.0.2 (2026-08-31)',
}

/** The reference of a result: that of EN 16931 also if no rules applied. */
function ruleReference(rules: XmlInvoiceRuleSet | undefined): string {
    return rules === undefined || rules === 'EN 16931'
        ? ruleReferences['EN 16931']
        : ruleReferences['XRechnung 3.0.2']
}

/** The rules of a result: EN 16931, and XRechnung on top of it. */
function checkedRules(rules: XmlInvoiceRuleSet): XmlInvoiceRuleSet[] {
    return rules === 'EN 16931' ? [rules] : ['EN 16931', rules]
}

/**
 * Builds the JSON report of a result of
 * `validateXmlInvoice()` for the XML it checked, so that the report can be
 * stored or sent and matched to its invoice: the status, profile and
 * syntax, the number of errors and warnings, every finding, the name, size
 * and SHA-256 hash of the XML, the version of RentnerPDF and of the rules.
 * The viewer's **Download report** saves the same report.
 *
 * Pass the XML that the validation checked; the report hashes it as it is,
 * and a string as UTF-8. The report holds no time, so the same input gives
 * the same report, and `JSON.stringify()` writes its keys in a fixed order.
 */
export async function createXmlInvoiceReport(
    validation: XmlInvoiceValidation,
    xml: XmlInvoiceSource,
    options: XmlInvoiceReportOptions = {},
): Promise<XmlInvoiceReport> {
    const bytes = xmlInvoiceBytes(xml)
    const sha256 = await sha256Hex(bytes)
    const report =
        validation.status === 'valid' || validation.status === 'invalid'
            ? validation
            : undefined
    const described =
        validation.status === 'not-validatable' ? validation : report
    const findings = report?.findings ?? []
    const errors = findings.filter(
        (finding) => finding.severity === 'error',
    ).length
    return {
        format: 'rentnerpdf-invoice-validation',
        formatVersion: 1,
        generator: { name: 'RentnerPDF', version: packageVersion },
        file: {
            name: options.fileName ?? null,
            size: bytes.byteLength,
            sha256,
        },
        status: validation.status,
        message:
            validation.status === 'not-validatable' ||
            validation.status === 'unreadable'
                ? validation.message
                : null,
        syntax: described?.syntax ?? null,
        profile: described?.profile ?? null,
        specificationId: described?.specificationId ?? null,
        rules: {
            checked: report ? checkedRules(report.rules) : [],
            reference: ruleReference(report?.rules),
        },
        errors,
        warnings: findings.length - errors,
        truncated: report?.truncated ?? false,
        unchecked: (report?.unchecked ?? []).map(({ code, message }) => ({
            code,
            message,
        })),
        findings: findings.map(
            ({ rule, severity, fields, line, column, path, message }) => ({
                rule,
                severity,
                fields: [...fields],
                line,
                column,
                path,
                message,
            }),
        ),
        note: validationNote,
    }
}
