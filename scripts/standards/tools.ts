// The validators of the standards checks, pinned with their SHA-256
// checksums: veraPDF for PDF/A and PDF/UA, Mustang for ZUGFeRD / Factur-X,
// the KoSIT Validator with the official XRechnung scenarios, and the CEN
// validation artefacts of EN 16931 for the other profiles.
// `bun scripts/validate-pdf.ts --install` downloads them into the tools
// directory and verifies each download before it is used.
import { createHash } from 'node:crypto'
import {
    existsSync,
    mkdirSync,
    readFileSync,
    renameSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

export interface Tool {
    readonly name: string
    readonly version: string
    readonly url: string
    readonly sha256: string
    /** File name in the tools directory. */
    readonly file: string
}

/** veraPDF's greenfield command-line validator (GPL-3.0 or MPL-2.0). */
export const verapdf: Tool = {
    name: 'veraPDF',
    version: '1.30.4',
    url: 'https://repo1.maven.org/maven2/org/verapdf/apps/cli/1.30.4/cli-1.30.4.jar',
    sha256: 'f00c4d2a18dd3af7e9450bc9ac6688726fc4acf1a9d97d52e3e992021e84f93e',
    file: 'verapdf-cli-1.30.4.jar',
}

/** Mustangproject's command-line tool (Apache-2.0). */
export const mustang: Tool = {
    name: 'Mustang',
    version: '2.26.0',
    url: 'https://repo1.maven.org/maven2/org/mustangproject/Mustang-CLI/2.26.0/Mustang-CLI-2.26.0.jar',
    sha256: '42d7868cb68264874a7b8cab4c3587b03b23ccc7cd72373da917f66758bb9736',
    file: 'Mustang-CLI-2.26.0.jar',
}

/** The standalone KoSIT Validator (Apache-2.0). */
export const kosit: Tool = {
    name: 'KoSIT Validator',
    version: '1.6.3',
    url: 'https://github.com/itplr-kosit/validator/releases/download/v1.6.3/validator-1.6.3-standalone.jar',
    sha256: '799e64befca97d4080e03608c80b85dd5a5ecc5f4ae4f35d1116ec2855b9a7c9',
    file: 'validator-1.6.3-standalone.jar',
}

/** The XRechnung 3.0.2 configuration released with KoSIT Validator 1.6.3. */
export const xrechnung: Tool = {
    name: 'KoSIT XRechnung configuration',
    version: '3.0.2 (2026-08-31)',
    url: 'https://github.com/itplr-kosit/validator-configuration-xrechnung/releases/download/v2026-08-31/xrechnung-3.0.2-validator-configuration-2026-08-31.zip',
    sha256: '2530cd107c414511c5d0462ec10f886910395abfca820db82e83d70bf01221a8',
    file: 'xrechnung-3.0.2-validator-configuration-2026-08-31.zip',
}

const cenVersion = '1.3.17'

/** A part of the CEN validation artefacts of EN 16931 (EUPL-1.2). */
function cen(syntax: 'cii' | 'ubl', sha256: string): Tool {
    return {
        name: `CEN validation artefacts (${syntax.toUpperCase()})`,
        version: cenVersion,
        url: `https://github.com/ConnectingEurope/eInvoicing-EN16931/releases/download/validation-${cenVersion}/en16931-${syntax}-${cenVersion}.zip`,
        sha256,
        file: `en16931-${syntax}-${cenVersion}.zip`,
    }
}

/**
 * The CEN validation artefacts that check every profile but XRechnung,
 * whose configuration above brings the release 1.3.16.
 */
export const cenCii = cen(
    'cii',
    'e5f3235824b6b38454b1d54cf3f14e01efb5b33971fbefc4e64997d0ef619e89',
)
export const cenUbl = cen(
    'ubl',
    'bf02a0e3f6cbe692a4a28e70be7bdcaded5612b4169b543e13d6cb4f33c29e92',
)

export const tools: readonly Tool[] = [
    verapdf,
    mustang,
    kosit,
    xrechnung,
    cenCii,
    cenUbl,
]

const root = fileURLToPath(new URL('../../', import.meta.url))

/** Where the tools go unless `--tools` says otherwise; ignored by Git. */
export const defaultToolsDirectory = resolve(
    root,
    'node_modules/.cache/rentnerpdf-standards',
)

function checksum(bytes: Uint8Array): string {
    return createHash('sha256').update(bytes).digest('hex')
}

/** The tool's path when it is in `directory` with the pinned checksum. */
export function verifiedTool(
    tool: Tool,
    directory: string,
): string | undefined {
    const path = join(directory, tool.file)
    if (!existsSync(path)) return undefined
    return checksum(readFileSync(path)) === tool.sha256 ? path : undefined
}

/**
 * Downloads the tools that are missing from `directory`, by default all of
 * them, and verifies their checksums; a download with another checksum is
 * deleted and fails.
 */
export async function installTools(
    directory: string,
    wanted: readonly Tool[] = tools,
): Promise<void> {
    mkdirSync(directory, { recursive: true })
    async function install(tool: Tool): Promise<void> {
        if (verifiedTool(tool, directory) !== undefined) return
        console.log(`Downloading ${tool.name} ${tool.version} from ${tool.url}`)
        const response = await fetch(tool.url)
        if (!response.ok) {
            throw new Error(`${tool.url}: HTTP ${response.status}`)
        }
        const bytes = new Uint8Array(await response.arrayBuffer())
        const actual = checksum(bytes)
        if (actual !== tool.sha256) {
            throw new Error(
                `${tool.name} ${tool.version} has SHA-256 ${actual}, expected ${tool.sha256}; nothing was installed`,
            )
        }
        const path = join(directory, tool.file)
        const partial = `${path}.partial`
        writeFileSync(partial, bytes)
        rmSync(path, { force: true })
        renameSync(partial, path)
    }
    await Promise.all(wanted.map(install))
}

/** The path of the tool in `directory`, installed as `installTools`. */
export async function installTool(
    tool: Tool,
    directory: string,
): Promise<string> {
    await installTools(directory, [tool])
    return join(directory, tool.file)
}
