import host from '#rentnerpdf-native'
import { linuxUsesMusl } from './linux-libc.ts'

/** Exports of the native Node-API module, typed by the generated declarations. */
export type NativeBinding = typeof import('./binding.generated.js')

/** Options for {@link loadNativeBinding}; defaults come from the running process. */
export interface NativeLoadOptions {
    /** Absolute path to a `.node` file that is tried first (development override). */
    libraryPath?: string | undefined
    /** Native package platform name such as `linux-x64-gnu`; detected when omitted. */
    target?: string | undefined
}

const nativeTargetPattern =
    /^(?:win32-(?:x64|arm64)-msvc|linux-(?:x64|arm64)-(?:gnu|musl))$/

let cachedBinding: NativeBinding | undefined

/**
 * Returns the native package platform name, for example `linux-x64-musl`,
 * or `undefined` when RentnerPDF ships no native binary for it.
 */
export function nativeTargetName(
    platform: string,
    arch: string,
    musl: boolean,
): string | undefined {
    if (arch !== 'x64' && arch !== 'arm64') return undefined
    if (platform === 'win32') return `win32-${arch}-msvc`
    if (platform === 'linux') return `linux-${arch}-${musl ? 'musl' : 'gnu'}`
    return undefined
}

/**
 * Loads an explicit library path first, then the matching optional platform
 * package, then a local binary next to this loader.
 */
export function loadNativeBinding(
    options: NativeLoadOptions = {},
): NativeBinding {
    if (typeof globalThis.process?.getBuiltinModule !== 'function') {
        throw new Error('The native RentnerPDF binding requires Node.js or Bun')
    }
    const libraryPath =
        options.libraryPath ?? process.env.RENTNERPDF_NATIVE_LIBRARY_PATH
    const failures: unknown[] = []
    if (libraryPath) {
        try {
            return host.loadLibrary(libraryPath)
        } catch (error) {
            failures.push(error)
        }
    }
    const { platform, arch } = process
    const target =
        options.target ??
        nativeTargetName(
            platform,
            arch,
            platform === 'linux' && linuxUsesMusl(),
        )
    const supportedTarget = target && nativeTargetPattern.test(target)
    if (supportedTarget) {
        try {
            return host.loadOptionalBinding(target)
        } catch (error) {
            failures.push(error)
        }
        try {
            return host.loadLocalBinding(target)
        } catch (error) {
            failures.push(error)
        }
    }
    const message = supportedTarget
        ? `Cannot load rentnerpdf.${target}.node. Install @rentnerkev/pdf-${target} via optional dependencies or build from source.`
        : `RentnerPDF has no native binding for ${platform}-${arch}. Use the bundled WebAssembly backend (\`backend: 'auto'\` or \`'wasm'\`).`
    throw new Error(message, { cause: failures })
}

/** Returns the native binding, loading it once on first use. */
export function nativeBinding(): NativeBinding {
    cachedBinding ??= loadNativeBinding()
    return cachedBinding
}
