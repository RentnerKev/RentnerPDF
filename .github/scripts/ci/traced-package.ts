import { readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'

// What a framework's server output (Nitro's `.output/server`, Next.js'
// `.next/standalone`) carries of `@rentnerkev/pdf` after file tracing:
// the fonts, the WebAssembly engine as fallback and the native bindings,
// all of them or only the deployment target's.

/** A file of a server output and its size in bytes. */
export interface OutputFile {
    readonly path: string
    readonly size: number
}

/** All files below `directory`, with their sizes. */
export function outputFiles(directory: string): OutputFile[] {
    return readdirSync(directory, { withFileTypes: true, recursive: true })
        .filter((entry) => entry.isFile())
        .map((entry) => {
            const path = join(entry.parentPath, entry.name)
            return { path, size: statSync(path).size }
        })
}

const packageFile = /[\\/]@rentnerkev[\\/]pdf[\\/](.+)$/

/** The package's files in an output, by path inside the package, with sizes. */
export function packageFiles(
    files: readonly OutputFile[],
): Map<string, number> {
    const found = new Map<string, number>()
    for (const { path, size } of files) {
        const inside = packageFile.exec(path)?.[1]?.replaceAll('\\', '/')
        if (inside !== undefined) found.set(inside, size)
    }
    return found
}

const nativeBinding = /^dist\/native\/rentnerpdf\.([\w-]+)\.node$/

/** What a server output holds of the package. */
export interface TracedPackage {
    /** The napi-rs targets of the native bindings, sorted. */
    readonly targets: string[]
    /** Bytes of all package files in the output. */
    readonly bytes: number
}

/**
 * Checks the package files of a server output: the fonts, the WebAssembly
 * engine and the host's native binding must be there; with `only`, no
 * other native binding may be.
 */
export function checkTracedPackage(
    files: ReadonlyMap<string, number>,
    host: string,
    only?: string,
): TracedPackage {
    const targets = [...files.keys()]
        .flatMap((path) => nativeBinding.exec(path)?.[1] ?? [])
        .toSorted()
    const required = [
        'dist/fonts/NotoSans-Regular.ttf',
        'dist/wasm/pkg/rentnerpdf_wasm.js',
        'dist/wasm/pkg/rentnerpdf_wasm_bg.wasm',
        `dist/native/rentnerpdf.${host}.node`,
    ]
    const missing = required.filter((path) => !files.has(path))
    if (missing.length > 0)
        throw new Error(
            `The server output lacks ${missing.map((path) => `@rentnerkev/pdf/${path}`).join(', ')}`,
        )
    if (only !== undefined && targets.join() !== only)
        throw new Error(
            `The server output has the native bindings ${targets.join(', ')}; expected only ${only}`,
        )
    const bytes = [...files.values()].reduce((sum, size) => sum + size, 0)
    return { targets, bytes }
}

/** A size in megabytes with one decimal. */
export const megabytes = (bytes: number): string =>
    `${(bytes / 1024 / 1024).toFixed(1)} MB`
