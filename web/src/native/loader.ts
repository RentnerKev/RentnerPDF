import { linuxUsesMusl } from './linux-libc.ts'

/** Exports of the native Node-API module, typed by the generated declarations. */
export type NativeBinding = typeof import('./binding.generated.js')

/** Options for {@link loadNativeBinding}; defaults come from the running process. */
export interface NativeLoadOptions {
    /** Absolute path to a `.node` file that is tried first (development override). */
    libraryPath?: string | undefined
    /** napi-rs target name such as `linux-x64-gnu`; detected when omitted. */
    target?: string | undefined
}

/**
 * Literal URLs keep each bundled binary visible to server file tracers;
 * `@vite-ignore` keeps bundlers from copying them into client output,
 * where a native addon never loads.
 */
function bundledBinary(id: string): URL {
    switch (id) {
        case 'win32-x64-msvc':
            return new URL(
                /* @vite-ignore */ './rentnerpdf.win32-x64-msvc.node',
                import.meta.url,
            )
        case 'win32-arm64-msvc':
            return new URL(
                /* @vite-ignore */ './rentnerpdf.win32-arm64-msvc.node',
                import.meta.url,
            )
        case 'linux-x64-gnu':
            return new URL(
                /* @vite-ignore */ './rentnerpdf.linux-x64-gnu.node',
                import.meta.url,
            )
        case 'linux-x64-musl':
            return new URL(
                /* @vite-ignore */ './rentnerpdf.linux-x64-musl.node',
                import.meta.url,
            )
        case 'linux-arm64-gnu':
            return new URL(
                /* @vite-ignore */ './rentnerpdf.linux-arm64-gnu.node',
                import.meta.url,
            )
        case 'linux-arm64-musl':
            return new URL(
                /* @vite-ignore */ './rentnerpdf.linux-arm64-musl.node',
                import.meta.url,
            )
        default:
            throw new Error(`No bundled native binary for ${id}`)
    }
}

let hostRequire: NodeJS.Require | undefined

function loadHostModule(path: URL | string): NativeBinding {
    hostRequire ??= process
        .getBuiltinModule('module')
        .createRequire(import.meta.url)
    return hostRequire(
        typeof path === 'string'
            ? path
            : process.getBuiltinModule('url').fileURLToPath(path),
    ) as NativeBinding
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
    if (arch !== 'x64' && arch !== 'arm64') return undefined
    if (platform === 'win32') return `win32-${arch}-msvc`
    if (platform === 'linux') return `linux-${arch}-${musl ? 'musl' : 'gnu'}`
    return undefined
}

/**
 * Loads an explicit library path first, then the matching binary next to this
 * loader, whether built locally or installed from npm.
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
            return loadHostModule(libraryPath)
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
    if (target) {
        try {
            return loadHostModule(bundledBinary(target))
        } catch (error) {
            failures.push(error)
        }
    }
    const message = target
        ? `Cannot load rentnerpdf.${target}.node from @rentnerkev/pdf. Reinstall the package or build the native binding from source.`
        : `RentnerPDF has no native binding for ${platform}-${arch}. Use the bundled WebAssembly backend (\`backend: 'auto'\` or \`'wasm'\`).`
    throw new Error(message, { cause: failures })
}

/** Returns the native binding, loading it once on first use. */
export function nativeBinding(): NativeBinding {
    cachedBinding ??= loadNativeBinding()
    return cachedBinding
}
