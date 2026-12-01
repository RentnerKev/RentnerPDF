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

// macOS has no native package (no Apple CI); it uses the WebAssembly backend.
const supportedTargets = new Set([
    'win32-x64-msvc',
    'win32-arm64-msvc',
    'linux-x64-gnu',
    'linux-x64-musl',
    'linux-arm64-gnu',
    'linux-arm64-musl',
])

/**
 * Loads the platform package of a target. The literal specifiers next to a
 * local `createRequire` let file tracers (Next.js output tracing, Nitro,
 * Vercel) find the packages and copy the installed binary; a wrapper around
 * `require` would hide them.
 */
function requirePlatformPackage(target: string): NativeBinding {
    const require = createRequire(import.meta.url)
    switch (target) {
        case 'win32-x64-msvc':
            return require('@rentnerkev/pdf-win32-x64-msvc') as NativeBinding
        case 'win32-arm64-msvc':
            return require('@rentnerkev/pdf-win32-arm64-msvc') as NativeBinding
        case 'linux-x64-gnu':
            return require('@rentnerkev/pdf-linux-x64-gnu') as NativeBinding
        case 'linux-x64-musl':
            return require('@rentnerkev/pdf-linux-x64-musl') as NativeBinding
        case 'linux-arm64-gnu':
            return require('@rentnerkev/pdf-linux-arm64-gnu') as NativeBinding
        case 'linux-arm64-musl':
            return require('@rentnerkev/pdf-linux-arm64-musl') as NativeBinding
        default:
            throw new Error(`No platform package for ${target}`)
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
 * Loads the native binding: an explicit library path first, then a locally
 * built binary next to this file, then the matching platform package.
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
        ...(target
            ? [
                  // A local build next to this file (`bun run build:native`).
                  () => requireFile(`./rentnerpdf.${target}.node`),
              ]
            : []),
        ...(target ? [() => requirePlatformPackage(target)] : []),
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
        ? `Cannot load the RentnerPDF native binding for ${target}. Reinstall dependencies so that the optional package @rentnerkev/pdf-${target} is installed (lockfiles created on another OS can omit it).`
        : `RentnerPDF has no native binding for ${platform}. Use the WebAssembly backend (\`backend: 'auto'\` or \`'wasm'\`) with @rentnerkev/pdf-wasm.`
    throw new Error(message, { cause: failures })
}

/** Returns the native binding, loading it once on first use. */
export function nativeBinding(): NativeBinding {
    cachedBinding ??= loadNativeBinding()
    return cachedBinding
}
