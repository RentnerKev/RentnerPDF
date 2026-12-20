// Validates the invoice corpus with the KoSIT Validator and the XRechnung
// 3.0.2 configuration (whose scenarios cover EN 16931 too) and compares
// what it reports with the recorded findings of each case and with
// RentnerPDF's `validateXmlInvoice()`. Disagreement on validity or on the
// rule identifiers fails, except for the deliberate deviations below and
// the cases whose `deviation` records what RentnerPDF reports instead.
//
//     bun scripts/standards/invoice-validation.ts --java <java>            # compare
//     bun scripts/standards/invoice-validation.ts --java <java> --record   # record KoSIT's findings
import {
    existsSync,
    mkdirSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { join, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import {
    caseXml,
    type ExpectedFindings,
    type InvoiceCase,
    invoiceCases,
    recordExpected,
} from './invoice-corpus.ts'
import {
    defaultToolsDirectory,
    kosit,
    verifiedTool,
    xrechnung,
} from './tools.ts'
import { extractKositConfiguration, runKosit } from './validators.ts'

/**
 * Rules whose findings the comparison leaves out: the warnings about
 * elements that EN 16931 does not use, which RentnerPDF does not report.
 */
const deviations: readonly RegExp[] = [/^UBL-CR-\d+$/, /^CII-SR-\d+$/]

const isDeviation = (rule: string) =>
    deviations.some((pattern) => pattern.test(rule))

/**
 * The findings of a KoSIT report by severity; information is left out. A
 * message keeps the level of its Schematron flag; the custom levels of the
 * scenario, such as XRechnung's errors for CII-SR-452, apply on top as in
 * KoSIT's assessment.
 */
export function kositFindings(report: string): ExpectedFindings {
    const customLevels = new Map<string, string>()
    for (const [, level, rule] of report.matchAll(
        /<(?:\w+:)?customLevel\b[^>]*?\blevel="(\w+)"[^>]*>([^<]*)</g,
    ))
        customLevels.set(rule!.trim(), level!)
    const errors = new Set<string>()
    const warnings = new Set<string>()
    for (const [, flagged, code] of report.matchAll(
        /<rep:message\b[^>]*?\blevel="(\w+)"[^>]*?\bcode="([^"]*)"/g,
    )) {
        // Messages of the XML Schema have codes such as cvc-complex-type.2.4.a.
        const rule = code!.startsWith('cvc-') ? 'XSD' : code!
        const level = customLevels.get(rule) ?? flagged
        if (level === 'error') errors.add(rule)
        else if (level === 'warning') warnings.add(rule)
    }
    return {
        errors: [...errors].toSorted(),
        warnings: [...warnings].toSorted(),
    }
}

const sameRules = (left: readonly string[], right: readonly string[]) =>
    left.length === right.length && left.every((rule, i) => rule === right[i])

/** The findings without the deliberate deviations, which are warnings. */
function comparable(findings: ExpectedFindings): ExpectedFindings {
    return {
        errors: findings.errors,
        warnings: findings.warnings.filter((rule) => !isDeviation(rule)),
    }
}

/**
 * Differences between two sets of findings. With schema errors KoSIT does
 * not check the Schematron rules, so only the schema errors count.
 */
export function differences(
    expected: ExpectedFindings,
    actual: ExpectedFindings,
): string[] {
    if (expected.errors.includes('XSD'))
        return actual.errors.includes('XSD')
            ? []
            : ['expected schema errors (XSD)']
    const left = comparable(expected)
    const right = comparable(actual)
    const issues: string[] = []
    for (const severity of ['errors', 'warnings'] as const) {
        if (sameRules(left[severity], right[severity])) continue
        const missing = left[severity].filter(
            (rule) => !right[severity].includes(rule),
        )
        const extra = right[severity].filter(
            (rule) => !left[severity].includes(rule),
        )
        issues.push(
            `${severity}: missing [${missing.join(', ')}], extra [${extra.join(', ')}]`,
        )
    }
    return issues
}

/** Invoices per run of the KoSIT Validator. */
const kositBatch = 100

interface Options {
    readonly java: string
    readonly out: string
    readonly record: boolean
    readonly tools?: string
}

/** KoSIT's findings for each case, by case name. */
function validateWithKosit(
    { java, out, tools }: Options,
    cases: readonly InvoiceCase[],
): Map<string, ExpectedFindings> {
    const directory = tools ?? defaultToolsDirectory
    const jar = verifiedTool(kosit, directory)
    const configuration = verifiedTool(xrechnung, directory)
    if (jar === undefined || configuration === undefined)
        throw new Error(
            'The KoSIT Validator is missing: run bun scripts/validate-pdf.ts --install',
        )
    const files = join(out, 'cases')
    rmSync(files, { recursive: true, force: true })
    mkdirSync(files, { recursive: true })
    const paths = cases.map((invoiceCase) => {
        const path = join(files, `${invoiceCase.name}.xml`)
        writeFileSync(path, caseXml(invoiceCase))
        return path
    })
    const workspace = extractKositConfiguration(configuration)
    try {
        console.log(`KoSIT ${kosit.version}: ${paths.length} invoices`)
        // In batches, since Windows limits a command line to 32,767
        // characters.
        for (let start = 0; start < paths.length; start += kositBatch) {
            const batch = paths.slice(start, start + kositBatch)
            const result = runKosit(java, jar, workspace, files, batch)
            if (result.error !== undefined) throw result.error
        }
    } finally {
        rmSync(workspace, { recursive: true, force: true })
    }
    return new Map(
        cases.map(({ name }) => {
            const report = join(files, `${name}-report.xml`)
            if (!existsSync(report))
                throw new Error(`KoSIT wrote no report for ${name}`)
            return [name, kositFindings(readFileSync(report, 'utf8'))]
        }),
    )
}

/** RentnerPDF's findings for each case, by case name. */
async function validateWithRentnerPdf(
    cases: readonly InvoiceCase[],
): Promise<Map<string, ExpectedFindings>> {
    const { validateXmlInvoice } = await import('../../web/src/index.ts')
    const results = new Map<string, ExpectedFindings>()
    for (const invoiceCase of cases) {
        // eslint-disable-next-line no-await-in-loop -- one case after the other
        const validation = await validateXmlInvoice(caseXml(invoiceCase))
        if (validation.status !== 'valid' && validation.status !== 'invalid')
            throw new Error(
                `${invoiceCase.name}: RentnerPDF did not check the invoice (${validation.status})`,
            )
        const rules = (severity: 'error' | 'warning') =>
            [
                ...new Set(
                    validation.findings
                        .filter((finding) => finding.severity === severity)
                        .map((finding) =>
                            finding.rule.startsWith('XSD-')
                                ? 'XSD'
                                : finding.rule,
                        ),
                ),
            ].toSorted()
        results.set(invoiceCase.name, {
            errors: rules('error'),
            warnings: rules('warning'),
        })
    }
    return results
}

/** Compares KoSIT with the recorded findings and with RentnerPDF. */
export async function compareInvoiceValidation(
    options: Options,
): Promise<boolean> {
    const cases = invoiceCases()
    const kositResults = validateWithKosit(options, cases)
    if (options.record) {
        recordExpected(kositResults)
        console.log(`Recorded KoSIT's findings for ${cases.length} invoices`)
        return true
    }
    const ours = await validateWithRentnerPdf(cases)
    let agreed = true
    for (const invoiceCase of cases) {
        const reported = kositResults.get(invoiceCase.name)!
        const problems = [
            ...differences(invoiceCase.expected, reported).map(
                (issue) => `KoSIT differs from the recorded findings: ${issue}`,
            ),
            ...differences(
                invoiceCase.deviation?.findings ?? reported,
                ours.get(invoiceCase.name)!,
            ).map((issue) =>
                invoiceCase.deviation === undefined
                    ? `RentnerPDF differs from KoSIT: ${issue}`
                    : `RentnerPDF differs from its deliberate deviation: ${issue}`,
            ),
        ]
        if (problems.length === 0) continue
        agreed = false
        console.error(`${invoiceCase.name}:\n  ${problems.join('\n  ')}`)
    }
    console.log(
        agreed
            ? `RentnerPDF and KoSIT agree on ${cases.length} invoices`
            : 'RentnerPDF and KoSIT disagree',
    )
    return agreed
}

if (import.meta.main) {
    const { values } = parseArgs({
        options: {
            java: { type: 'string', default: 'java' },
            out: { type: 'string', default: 'standards-output/invoices' },
            record: { type: 'boolean', default: false },
            tools: { type: 'string' },
        },
    })
    const agreed = await compareInvoiceValidation({
        java: values.java,
        out: resolve(values.out),
        record: values.record,
        tools: values.tools,
    })
    if (!agreed) process.exitCode = 1
}
