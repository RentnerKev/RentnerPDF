// Validates the invoice corpus with the KoSIT Validator and compares what
// it reports with the recorded findings of each case and with RentnerPDF's
// `validateXmlInvoice()`. XRechnung runs with the official configuration
// XRechnung 3.0.2, which brings the CEN validation artefacts 1.3.16; the
// other profiles run with its EN 16931 scenarios and the CEN validation
// artefacts 1.3.17. Each report must come from the scenario of the case's
// profile and syntax and carry an assessment. The verdicts must agree and
// so must the rule identifiers, except for the deliberate deviations below
// and the cases whose `deviation` records what RentnerPDF reports instead.
//
//     bun scripts/standards/invoice-validation.ts --java <java>            # compare
//     bun scripts/standards/invoice-validation.ts --java <java> --record   # record KoSIT's findings
import {
    existsSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { join, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import type { XmlInvoiceFinding } from '../../web/src/index.ts'
import {
    type CaseSnapshot,
    caseSnapshots,
    type ExpectedFindings,
    type InvoiceCase,
    recordExpected,
} from './invoice-corpus.ts'
import {
    cenCii,
    cenUbl,
    defaultToolsDirectory,
    kosit,
    type Tool,
    verifiedTool,
    xrechnung,
} from './tools.ts'
import {
    applyCenArtefacts,
    extractKositConfiguration,
    runKosit,
} from './validators.ts'

/**
 * Rules whose findings the comparison leaves out: the warnings about
 * elements that EN 16931 does not use, which RentnerPDF does not report.
 */
const deviations: readonly RegExp[] = [/^UBL-CR-\d+$/, /^CII-SR-\d+$/]

function isDeviation(rule: string) {
    return deviations.some((pattern) => pattern.test(rule))
}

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

/** KoSIT's verdict on an invoice and the findings it reported. */
export interface KositAssessment {
    readonly accepted: boolean
    readonly findings: ExpectedFindings
}

/**
 * The profile and the syntax that the base file's name gives, such as
 * `x.xrechnung.ubl.xml`. A case of `en16931` may edit the specification
 * identifier into one of another profile of EN 16931, such as BASIC.
 */
function kindOf(base: string): { xrechnung: boolean; syntax: string } {
    const [, profile, syntax] =
        /\.(en16931|xrechnung)\.(cii|ubl)\.xml$/.exec(base) ?? []
    if (profile === undefined || syntax === undefined)
        throw new Error(`${base}: the name gives no profile and syntax`)
    return { xrechnung: profile === 'xrechnung', syntax }
}

/** The scenario that KoSIT must choose for a case with this base. */
export function expectedScenario(base: string): RegExp {
    const { xrechnung: isXRechnung, syntax } = kindOf(base)
    const name = isXRechnung ? 'EN16931 XRechnung' : 'EN16931'
    return syntax === 'cii'
        ? new RegExp(`^${name} \\(CII\\)$`)
        : new RegExp(`^${name} \\(UBL (?:Invoice|CreditNote)\\)$`)
}

/**
 * KoSIT's assessment of a case from its report. A report must name the
 * matched scenario, which must be the case's, and accept or reject the
 * invoice; without a scenario it has no findings of the Schematron rules.
 * The verdict must follow from the findings: KoSIT rejects an invoice with
 * an error.
 */
export function kositAssessment(
    report: string,
    { name, base }: Pick<InvoiceCase, 'name' | 'base'>,
): KositAssessment {
    const scenario =
        /<rep:scenarioMatched>\s*<(?:\w+:)?scenario>\s*<(?:\w+:)?name>([^<]*)</.exec(
            report,
        )?.[1]
    if (scenario === undefined)
        throw new Error(`KoSIT matched no scenario for ${name}`)
    if (!expectedScenario(base).test(scenario.trim()))
        throw new Error(
            `KoSIT chose the scenario ${scenario.trim()} for ${name}`,
        )
    const assessed = /<rep:assessment>\s*<rep:(accept|reject)\b/.exec(
        report,
    )?.[1]
    if (assessed === undefined)
        throw new Error(`KoSIT assessed nothing for ${name}`)
    const findings = kositFindings(report)
    const accepted = assessed === 'accept'
    if (accepted !== (findings.errors.length === 0))
        throw new Error(
            `KoSIT's verdict on ${name} (${assessed}) does not follow from its errors [${findings.errors.join(', ')}]`,
        )
    return { accepted, findings }
}

function sameRules(left: readonly string[], right: readonly string[]) {
    return (
        left.length === right.length &&
        left.every((rule, i) => rule === right[i])
    )
}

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

/** RentnerPDF's verdict on an invoice and the findings it reported. */
interface Validation {
    readonly valid: boolean
    readonly findings: ExpectedFindings
}

interface Options {
    readonly java: string
    readonly out: string
    readonly record: boolean
    readonly tools?: string
}

/**
 * KoSIT's assessment of each case, by case name, with the rules of its
 * profile. Each run writes into a directory of its own under `out`, so that
 * runs side by side keep their reports.
 */
function validateWithKosit(
    { java, out, tools }: Options,
    snapshots: readonly CaseSnapshot[],
): Map<string, KositAssessment> {
    const directory = tools ?? defaultToolsDirectory
    function installed(tool: Tool): string {
        const path = verifiedTool(tool, directory)
        if (path === undefined)
            throw new Error(
                `${tool.name} is missing: run bun scripts/validate-pdf.ts --install`,
            )
        return path
    }
    const jar = installed(kosit)
    const configuration = installed(xrechnung)
    const artefacts = { cii: installed(cenCii), ubl: installed(cenUbl) }
    mkdirSync(out, { recursive: true })
    const files = mkdtempSync(join(out, 'cases-'))
    console.log(`Reports: ${files}`)
    for (const isXRechnung of [true, false]) {
        const paths = snapshots
            .filter(
                ({ invoiceCase }) =>
                    kindOf(invoiceCase.base).xrechnung === isXRechnung,
            )
            .map(({ invoiceCase, xml }) => {
                const path = join(files, `${invoiceCase.name}.xml`)
                writeFileSync(path, xml)
                return path
            })
        const workspace = extractKositConfiguration(configuration)
        try {
            if (!isXRechnung) applyCenArtefacts(workspace, artefacts)
            const rules = isXRechnung
                ? `${xrechnung.name} ${xrechnung.version}`
                : `CEN validation artefacts ${cenCii.version}`
            console.log(
                `KoSIT ${kosit.version}, ${rules}: ${paths.length} invoices`,
            )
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
    }
    return new Map(
        snapshots.map(({ invoiceCase }) => {
            const report = join(files, `${invoiceCase.name}-report.xml`)
            if (!existsSync(report))
                throw new Error(`KoSIT wrote no report for ${invoiceCase.name}`)
            return [
                invoiceCase.name,
                kositAssessment(readFileSync(report, 'utf8'), invoiceCase),
            ]
        }),
    )
}

/** The rules of the findings with a severity, each once. */
function brokenRules(
    findings: readonly XmlInvoiceFinding[],
    severity: XmlInvoiceFinding['severity'],
): string[] {
    return [
        ...new Set(
            findings
                .filter((finding) => finding.severity === severity)
                .map(({ rule }) => (rule.startsWith('XSD-') ? 'XSD' : rule)),
        ),
    ].toSorted()
}

/** RentnerPDF's verdict and findings for each case, by case name. */
async function validateWithRentnerPdf(
    snapshots: readonly CaseSnapshot[],
): Promise<Map<string, Validation>> {
    const { validateXmlInvoice } = await import('../../web/src/index.ts')
    const results = new Map<string, Validation>()
    for (const { invoiceCase, xml } of snapshots) {
        // eslint-disable-next-line no-await-in-loop -- one case after the other
        const validation = await validateXmlInvoice(xml)
        if (validation.status !== 'valid' && validation.status !== 'invalid')
            throw new Error(
                `${invoiceCase.name}: RentnerPDF did not check the invoice (${validation.status})`,
            )
        results.set(invoiceCase.name, {
            valid: validation.status === 'valid',
            findings: {
                errors: brokenRules(validation.findings, 'error'),
                warnings: brokenRules(validation.findings, 'warning'),
            },
        })
    }
    return results
}

function verdict(valid: boolean) {
    return valid ? 'valid' : 'invalid'
}

/**
 * Differences in the verdicts on a case: KoSIT's against the recorded
 * findings, RentnerPDF's against KoSIT's or, for a deliberate deviation,
 * against the findings it records.
 */
export function verdictDifferences(
    invoiceCase: InvoiceCase,
    assessment: KositAssessment,
    ours: Validation,
): string[] {
    const issues: string[] = []
    const recorded = invoiceCase.expected.errors.length === 0
    if (assessment.accepted !== recorded)
        issues.push(
            `KoSIT finds the invoice ${verdict(assessment.accepted)}, the recorded findings ${verdict(recorded)}`,
        )
    const expected =
        invoiceCase.deviation === undefined
            ? assessment.accepted
            : invoiceCase.deviation.findings.errors.length === 0
    if (ours.valid !== expected)
        issues.push(
            `RentnerPDF finds the invoice ${verdict(ours.valid)}, ${invoiceCase.deviation === undefined ? 'KoSIT' : 'its deliberate deviation'} ${verdict(expected)}`,
        )
    return issues
}

/** Compares KoSIT with the recorded findings and with RentnerPDF. */
export async function compareInvoiceValidation(
    options: Options,
): Promise<boolean> {
    const snapshots = caseSnapshots()
    const cases = snapshots.map(({ invoiceCase }) => invoiceCase)
    const kositResults = validateWithKosit(options, snapshots)
    if (options.record) {
        recordExpected(
            snapshots,
            new Map(
                [...kositResults].map(([name, { findings }]) => [
                    name,
                    findings,
                ]),
            ),
        )
        console.log(`Recorded KoSIT's findings for ${cases.length} invoices`)
        return true
    }
    const ours = await validateWithRentnerPdf(snapshots)
    let agreed = true
    for (const invoiceCase of cases) {
        const assessment = kositResults.get(invoiceCase.name)!
        const validation = ours.get(invoiceCase.name)!
        const problems = [
            ...verdictDifferences(invoiceCase, assessment, validation),
            ...differences(invoiceCase.expected, assessment.findings).map(
                (issue) => `KoSIT differs from the recorded findings: ${issue}`,
            ),
            ...differences(
                invoiceCase.deviation?.findings ?? assessment.findings,
                validation.findings,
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
