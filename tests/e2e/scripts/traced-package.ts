import { readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import {
    nativeBindingFile,
    npmPackageName,
    releasePackageNames,
} from '../../../.github/scripts/release/packages.ts'

// What a framework's server output (Nitro's `.output/server`, Next.js'
// `.next/standalone`) carries of `@rentnerkev/pdf` after file tracing:
// the fonts, the WebAssembly engine and the deployment target's addon.

/** A file of a server output and its size in bytes. */
export interface OutputFile {
    readonly path: string
    readonly size: number
}

/** All physical files below `directory`, without following package aliases. */
export function outputFiles(directory: string): OutputFile[] {
    // Bun's recursive readdir follows directory junctions on Windows, even
    // though its directory entries correctly identify them as symlinks.
    return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
        const path = join(directory, entry.name)
        if (entry.isDirectory()) return outputFiles(path)
        if (entry.isFile()) return [{ path, size: statSync(path).size }]
        return []
    })
}

const packageFile = /^(.*\/node_modules\/)(@rentnerkev\/[^/]+)\/(.+)$/
const releasePackages = new Set(releasePackageNames)

/**
 * Checks the traced main package, the host's single native package and
 * the placement of its addon. Returns the total size of the traced packages.
 */
export function checkTracedPackage(
    files: readonly OutputFile[],
    host: string,
): number {
    const hostPackage = `${npmPackageName}-${host}`
    const hostBinding = `rentnerpdf.${host}.node`
    const nativeRoots = new Set<string>()
    const addons: string[] = []
    const found = new Set<string>()
    let bytes = 0
    for (const { path, size } of files) {
        const normalized = path.replaceAll('\\', '/')
        const [, modules, name, inside] = packageFile.exec(normalized) ?? []
        if (nativeBindingFile.test(normalized.split('/').at(-1) ?? ''))
            addons.push(normalized)
        if (
            modules === undefined ||
            name === undefined ||
            !releasePackages.has(name)
        )
            continue
        if (name !== npmPackageName) nativeRoots.add(`${modules}${name}`)
        found.add(`${name}/${inside}`)
        bytes += size
    }

    const required = [
        `${npmPackageName}/package.json`,
        `${npmPackageName}/dist/fonts/NotoSans-Regular.ttf`,
        `${npmPackageName}/dist/wasm/pkg/rentnerpdf_wasm.js`,
        `${npmPackageName}/dist/wasm/pkg/rentnerpdf_wasm_bg.wasm`,
        `${hostPackage}/package.json`,
        `${hostPackage}/${hostBinding}`,
    ]
    const missing = required.filter((path) => !found.has(path))
    if (missing.length > 0)
        throw new Error(`The server output lacks ${missing.join(', ')}`)
    if (nativeRoots.size !== 1)
        throw new Error(
            `Expected only the ${hostPackage} native package; found ${[...nativeRoots].join(', ')}`,
        )
    if (addons.length !== 1)
        throw new Error(
            `Expected only ${hostPackage}/${hostBinding}; found ${addons.join(', ')}`,
        )
    return bytes
}

/** A size in megabytes with one decimal. */
export const megabytes = (bytes: number): string =>
    `${(bytes / 1024 / 1024).toFixed(1)} MB`
