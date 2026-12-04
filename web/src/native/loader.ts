/** Exports of the native Node-API module, typed by the generated declarations. */
export type NativeBinding = typeof import('./binding.generated.js')

/** Options for {@link loadNativeBinding}; defaults come from the running process. */
export interface NativeLoadOptions {
    /** Absolute path to a `.node` file that is tried first (development override). */
    libraryPath?: string | undefined
    /** napi-rs target name such as `linux-x64-gnu`; detected when omitted. */
    target?: string | undefined
}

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

/** Gets the native loader only on the host. */
function createBinaryLoader() {
    const modules = globalThis.process?.getBuiltinModule?.('module')
    const urls = globalThis.process?.getBuiltinModule?.('url')
    if (modules === undefined || urls === undefined) {
        throw new Error('The native RentnerPDF binding requires Node.js or Bun')
    }
    const require = modules.createRequire(import.meta.url)
    return (source: 'file' | 'bundled', id: string): NativeBinding =>
        require(
            source === 'file' ? id : urls.fileURLToPath(bundledBinary(id)),
        ) as NativeBinding
}

let binaryLoader: ReturnType<typeof createBinaryLoader> | undefined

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
    else return undefined
    return supportedTargets.has(name) ? name : undefined
}

function isMusl(): boolean {
    if (process.platform !== 'linux') return false
    try {
        const files = process.getBuiltinModule('fs')
        return files.readFileSync('/usr/bin/ldd', 'utf8').includes('musl')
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
    if (typeof globalThis.process?.getBuiltinModule !== 'function') {
        throw new Error('The native RentnerPDF binding requires Node.js or Bun')
    }
    const libraryPath =
        options.libraryPath ?? process.env.RENTNERPDF_NATIVE_LIBRARY_PATH
    const target =
        options.target ??
        nativeTargetName(process.platform, process.arch, isMusl())
    const candidates = [
        ['file', libraryPath],
        ['bundled', target],
    ] as const
    const failures: unknown[] = []
    for (const [source, id] of candidates) {
        if (!id) continue
        try {
            return (binaryLoader ??= createBinaryLoader())(source, id)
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
