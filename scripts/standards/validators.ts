import { spawnSync } from 'node:child_process'
import {
    closeSync,
    copyFileSync,
    existsSync,
    mkdtempSync,
    openSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, join } from 'node:path'
import { kosit, mustang, verapdf } from './tools.ts'

const outputOptions = { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 } as const

/**
 * Checks PDFs against a veraPDF flavour (PDF/A or PDF/UA). When one does
 * not conform to `standard`, a verbose second run prints the failed rules.
 */
export function validateFlavour(
    java: string,
    jar: string,
    flavour: string,
    standard: string,
    files: readonly string[],
): boolean {
    console.log(
        `veraPDF ${verapdf.version}, flavour ${flavour}: ${files.length} documents`,
    )
    const args = ['-jar', jar, '--flavour', flavour, '--format', 'text']
    const result = spawnSync(java, [...args, ...files], outputOptions)
    process.stdout.write(result.stdout)
    process.stderr.write(result.stderr)
    const passed = result.stdout
        .split('\n')
        .filter((line) => line.startsWith('PASS ')).length
    if (result.status === 0 && passed === files.length) return true
    console.error(
        `veraPDF: ${passed} of ${files.length} documents conform to ${standard}`,
    )
    // The failed rules, for the CI log.
    const details = spawnSync(java, [...args, '-v', ...files], outputOptions)
    process.stdout.write(details.stdout)
    return false
}

export function validateFacturX(
    java: string,
    jar: string,
    file: string,
    report?: string,
): boolean {
    console.log(`Mustang ${mustang.version}: ${file}`)
    const result = spawnSync(
        java,
        ['-jar', jar, '--no-notices', '--action', 'validate', '--source', file],
        outputOptions,
    )
    process.stderr.write(result.stderr ?? '')
    if (report !== undefined) writeFileSync(report, result.stdout ?? '')

    // The PDF, its embedded XML, and the hybrid document each have a result.
    const statuses = [
        ...(result.stdout ?? '').matchAll(/<summary status="(\w+)"/g),
    ]
    const valid =
        result.status === 0 &&
        statuses.length === 3 &&
        statuses.every((status) => status[1] === 'valid')
    if (!valid || report === undefined) {
        process.stdout.write(result.stdout ?? '')
    }
    if (!valid) console.error(`Mustang did not accept ${file}`)
    return valid
}

export interface XRechnungSample {
    readonly file: string
    readonly scenario: 'CII' | 'UBL Invoice' | 'UBL CreditNote'
}

/**
 * Extracts a verified ZIP archive into a new temporary directory, which the
 * caller removes.
 */
function extract(archive: string): string {
    const workspace = mkdtempSync(join(tmpdir(), 'rentnerpdf-kosit-'))
    const extracted =
        process.platform === 'win32'
            ? spawnSync(
                  'tar.exe',
                  ['-xf', archive, '-C', workspace],
                  outputOptions,
              )
            : spawnSync(
                  'unzip',
                  ['-q', archive, '-d', workspace],
                  outputOptions,
              )
    if (extracted.status !== 0) {
        rmSync(workspace, { recursive: true, force: true })
        throw new Error(
            `Could not extract the verified ${basename(archive)}.`,
            {
                cause: extracted.error ?? extracted.stderr,
            },
        )
    }
    return workspace
}

/**
 * Extracts the verified KoSIT configuration into a new temporary directory,
 * which the caller removes.
 */
export const extractKositConfiguration = extract

/** What the EN 16931 scenarios of the KoSIT configuration match. */
const plainEn16931 = "/text() = 'urn:cen.eu:en16931:2017'"

/**
 * The scenarios of the KoSIT configuration with those of EN 16931 for the
 * invoices of every specification based on EN 16931 but XRechnung, such as
 * the profiles BASIC and EXTENDED.
 */
export function en16931Scenarios(scenarios: string): string {
    const parts = scenarios.split(plainEn16931)
    // UBL invoices, UBL credit notes and CII.
    if (parts.length !== 4)
        throw new Error(
            `The KoSIT configuration has ${parts.length - 1} scenarios of EN 16931, expected 3`,
        )
    return parts.join(
        "[starts-with(., 'urn:cen.eu:en16931:2017') and not(contains(lower-case(.), 'xrechnung'))]",
    )
}

/**
 * Puts verified CEN validation artefacts in place of those of the extracted
 * KoSIT configuration in `workspace`, for the profiles besides XRechnung.
 */
export function applyCenArtefacts(
    workspace: string,
    { cii, ubl }: Readonly<Record<'cii' | 'ubl', string>>,
): void {
    for (const [archive, file, directory] of [
        [cii, 'EN16931-CII-validation', 'resources/cii/16b/xsl'],
        [ubl, 'EN16931-UBL-validation', 'resources/ubl/2.1/xsl'],
    ] as const) {
        const target = join(workspace, directory, `${file}.xsl`)
        if (!existsSync(target))
            throw new Error(`The KoSIT configuration has no ${file}.xsl`)
        const artefacts = extract(archive)
        try {
            copyFileSync(join(artefacts, 'xslt', `${file}.xslt`), target)
        } finally {
            rmSync(artefacts, { recursive: true, force: true })
        }
    }
    const scenarios = join(workspace, 'scenarios.xml')
    writeFileSync(scenarios, en16931Scenarios(readFileSync(scenarios, 'utf8')))
}

/**
 * Runs the KoSIT Validator on the files with the scenarios of the extracted
 * configuration in `workspace`; it writes `<name>-report.xml` into `out`.
 */
export function runKosit(
    java: string,
    jar: string,
    workspace: string,
    out: string,
    files: readonly string[],
): ReturnType<typeof spawnSync> {
    // On Windows KoSIT's stdin probe requires a file handle, even when
    // validating named files instead of data from stdin.
    const stdin = openSync(join(workspace, 'empty-stdin'), 'w+')
    try {
        return spawnSync(
            java,
            [
                '-jar',
                jar,
                '-s',
                join(workspace, 'scenarios.xml'),
                '-r',
                workspace,
                '-o',
                out,
                ...files,
            ],
            { ...outputOptions, stdio: [stdin, 'pipe', 'pipe'] },
        )
    } finally {
        closeSync(stdin)
    }
}

export function validateXRechnungen(
    java: string,
    jar: string,
    configuration: string,
    out: string,
    files: readonly XRechnungSample[],
): boolean {
    const workspace = extractKositConfiguration(configuration)
    try {
        const samples = files.map(({ file, scenario }) => ({
            file,
            scenario,
            report: join(out, `${basename(file, '.xml')}-report.xml`),
        }))
        for (const { report } of samples) rmSync(report, { force: true })

        console.log(
            `KoSIT ${kosit.version}: ${files.length} XRechnung documents`,
        )
        const result = runKosit(
            java,
            jar,
            workspace,
            out,
            files.map(({ file }) => file),
        )
        process.stdout.write(result.stdout ?? '')
        process.stderr.write(result.stderr ?? '')
        if (result.error !== undefined) console.error(result.error)

        const accepted = samples.map(({ file, scenario, report }) => {
            const xml = existsSync(report) ? readFileSync(report, 'utf8') : ''
            const matched =
                /<rep:scenarioMatched>\s*<s:scenario>\s*<s:name>([^<]+)<\/s:name>/.exec(
                    xml,
                )
            const valid =
                matched?.[1] === `EN16931 XRechnung (${scenario})` &&
                /<rep:assessment>\s*<rep:accept>/.test(xml)
            if (!valid) {
                console.error(
                    `KoSIT did not accept ${file} as XRechnung (${scenario}); report: ${report}`,
                )
            }
            return valid
        })
        return result.status === 0 && accepted.every(Boolean)
    } finally {
        rmSync(workspace, { recursive: true, force: true })
    }
}
