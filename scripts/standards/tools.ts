// The validators of the standards checks, pinned with their SHA-256
// checksums: veraPDF for PDF/A (and PDF/UA) and Mustang for ZUGFeRD /
// Factur-X invoices. Both are Java command-line tools, published as
// self-contained jars on Maven Central. `bun scripts/validate-pdf.ts
// --install` and the Standards workflow download them into the tools
// directory and verify each download before it is used.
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

export const tools: readonly Tool[] = [verapdf, mustang]

const root = fileURLToPath(new URL('../../', import.meta.url))

/** Where the tools go unless `--tools` says otherwise; ignored by Git. */
export const defaultToolsDirectory = resolve(
    root,
    'node_modules/.cache/rentnerpdf-standards',
)

const sha256 = (bytes: Uint8Array): string =>
    createHash('sha256').update(bytes).digest('hex')

/** The tool's path when it is in `directory` with the pinned checksum. */
export function verifiedTool(
    tool: Tool,
    directory: string,
): string | undefined {
    const path = join(directory, tool.file)
    if (!existsSync(path)) return undefined
    return sha256(readFileSync(path)) === tool.sha256 ? path : undefined
}

/**
 * Downloads the tools that are missing from `directory` and verifies their
 * checksums; a download with another checksum is deleted and fails.
 */
export async function installTools(directory: string): Promise<void> {
    mkdirSync(directory, { recursive: true })
    const install = async (tool: Tool): Promise<void> => {
        if (verifiedTool(tool, directory) !== undefined) return
        console.log(`Downloading ${tool.name} ${tool.version} from ${tool.url}`)
        const response = await fetch(tool.url)
        if (!response.ok) {
            throw new Error(`${tool.url}: HTTP ${response.status}`)
        }
        const bytes = new Uint8Array(await response.arrayBuffer())
        const actual = sha256(bytes)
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
    await Promise.all(tools.map(install))
}
