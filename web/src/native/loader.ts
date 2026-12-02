import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'

/** Exports of the native Node-API module, typed by the generated declarations. */
export type NativeBinding = typeof import('./binding.generated.js')

/** Options for {@link loadNativeBinding}; defaults come from the running process. */
export interface NativeLoadOptions {
    /** Absolute path to a `.node` file that is tried first (development override). */
    libraryPath?: string | undefined
    /** napi-rs target name such as `linux-x64-gnu`; detected when omitted. */
    target?: string | undefined
}

// `createRequire` is only called inside functions: browser bundles of the
// main entry replace `node:module` with an empty module, so nothing may call
// it while loading.
let nodeRequire: NodeJS.Require | undefined
const requireFile = (id: string): NativeBinding =>
    (nodeRequire ??= createRequire(import.meta.url))(id) as NativeBinding

// macOS uses the bundled WebAssembly engine.
const supportedTargets = new Set([
    'win32-x64-msvc',
    'win32-arm64-msvc',
    'linux-x64-gnu',
    'linux-x64-musl',
    'linux-arm64-gnu',
    'linux-arm64-musl',
])

/**
 * Loads the selected addon. Literal paths keep the binaries visible to file
 * tracers such as Next.js and Nitro.
 */
function requireBundledBinary(target: string): NativeBinding {
    const require = createRequire(import.meta.url)
    switch (target) {
        case 'win32-x64-msvc':
            return require('./rentnerpdf.win32-x64-msvc.node') as NativeBinding
        case 'win32-arm64-msvc':
            return require('./rentnerpdf.win32-arm64-msvc.node') as NativeBinding
        case 'linux-x64-gnu':
            return require('./rentnerpdf.linux-x64-gnu.node') as NativeBinding
        case 'linux-x64-musl':
            return require('./rentnerpdf.linux-x64-musl.node') as NativeBinding
        case 'linux-arm64-gnu':
            return require('./rentnerpdf.linux-arm64-gnu.node') as NativeBinding
        case 'linux-arm64-musl':
            return require('./rentnerpdf.linux-arm64-musl.node') as NativeBinding
        default:
            throw new Error(`No bundled native binary for ${target}`)
    }
}

let cachedBinding: NativeBinding | undefined

/**
 * Returns the napi-rs target name for a platform, for example `linux-x64-musl`,
 * or `undefined` when RentnerPDF ships no native binary for it.
 */
export function nativeTargetName(
    platform: string,
    arch: string,
    musl: boolean,
): string | undefined {
    let name: string
    if (platform === 'win32') name = `win32-${arch}-msvc`
    else if (platform === 'linux')
        name = `linux-${arch}-${musl ? 'musl' : 'gnu'}`
    else name = `${platform}-${arch}`
    return supportedTargets.has(name) ? name : undefined
}

function isMusl(): boolean {
    if (process.platform !== 'linux') return false
    try {
        return readFileSync('/usr/bin/ldd', 'utf8').includes('musl')
    } catch {
        const report = process.report?.getReport() as
            { header?: { glibcVersionRuntime?: string } } | undefined
        return report?.header?.glibcVersionRuntime === undefined
    }
}

/**
 * Loads an explicit library path first, then the matching binary next to this
 * loader, whether built locally or installed from npm.
 */
export function loadNativeBinding(
    options: NativeLoadOptions = {},
): NativeBinding {
    const libraryPath =
        options.libraryPath ?? process.env.RENTNERPDF_NATIVE_LIBRARY_PATH
    const target =
        options.target ??
        nativeTargetName(process.platform, process.arch, isMusl())
    const candidates: (() => NativeBinding)[] = [
        ...(libraryPath ? [() => requireFile(libraryPath)] : []),
        ...(target ? [() => requireBundledBinary(target)] : []),
    ]
    const failures: unknown[] = []
    for (const load of candidates) {
        try {
            return load()
        } catch (error) {
            failures.push(error)
        }
    }
    const platform = `${process.platform}-${process.arch}`
    const message = target
        ? `Cannot load rentnerpdf.${target}.node from @rentnerkev/pdf. Reinstall the package or build the native binding from source.`
        : `RentnerPDF has no native binding for ${platform}. Use the bundled WebAssembly backend (\`backend: 'auto'\` or \`'wasm'\`).`
    throw new Error(message, { cause: failures })
}

/** Returns the native binding, loading it once on first use. */
export function nativeBinding(): NativeBinding {
    cachedBinding ??= loadNativeBinding()
    return cachedBinding
}
