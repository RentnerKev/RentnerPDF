import { spawnSync } from 'node:child_process'
import {
    closeSync,
    existsSync,
    mkdtempSync,
    openSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, join } from 'node:path'
import { kosit, mustang } from './tools.ts'

const outputOptions = { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 } as const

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

export function validateXRechnungen(
    java: string,
    jar: string,
    configuration: string,
    out: string,
    files: readonly XRechnungSample[],
): boolean {
    const workspace = mkdtempSync(join(tmpdir(), 'rentnerpdf-kosit-'))
    try {
        const extracted =
            process.platform === 'win32'
                ? spawnSync(
                      'tar.exe',
                      ['-xf', configuration, '-C', workspace],
                      outputOptions,
                  )
                : spawnSync(
                      'unzip',
                      ['-q', configuration, '-d', workspace],
                      outputOptions,
                  )
        if (extracted.status !== 0) {
            throw new Error(
                'Could not extract the verified KoSIT configuration.',
                { cause: extracted.error ?? extracted.stderr },
            )
        }

        const samples = files.map(({ file, scenario }) => ({
            file,
            scenario,
            report: join(out, `${basename(file, '.xml')}-report.xml`),
        }))
        for (const { report } of samples) rmSync(report, { force: true })

        // On Windows KoSIT's stdin probe requires a file handle, even when
        // validating named files instead of data from stdin.
        const stdin = openSync(join(workspace, 'empty-stdin'), 'w+')
        try {
            console.log(
                `KoSIT ${kosit.version}: ${files.length} XRechnung documents`,
            )
            const result = spawnSync(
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
                    ...files.map(({ file }) => file),
                ],
                { ...outputOptions, stdio: [stdin, 'pipe', 'pipe'] },
            )
            process.stdout.write(result.stdout ?? '')
            process.stderr.write(result.stderr ?? '')
            if (result.error !== undefined) console.error(result.error)

            const accepted = samples.map(({ file, scenario, report }) => {
                const xml = existsSync(report)
                    ? readFileSync(report, 'utf8')
                    : ''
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
            closeSync(stdin)
        }
    } finally {
        rmSync(workspace, { recursive: true, force: true })
    }
}
