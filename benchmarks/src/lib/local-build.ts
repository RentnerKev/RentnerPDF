import { existsSync } from 'node:fs'
import { lstat, readFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { linuxUsesMusl } from '../../../web/src/native/linux-libc.ts'
import { directorySize } from './directory-size.ts'
import type { InstallSize } from './install-size.ts'
import { isRecord } from './record.ts'

// The harness benchmarks the current checkout. `bun run build` writes dist/
// and the native binary in web/src/native. `bun run build:wasm` writes the
// WebAssembly engine in web/src/wasm/pkg.
const repositoryRoot = fileURLToPath(new URL('../../../', import.meta.url))
const distDir = join(repositoryRoot, 'dist')
const distNativeDir = join(distDir, 'native')
const distWasmDir = join(distDir, 'wasm', 'pkg')
const wasmDir = join(repositoryRoot, 'web', 'src', 'wasm', 'pkg')

export interface WasmBuild {
    /** The WebAssembly glue, `rentnerpdf_wasm.js`. */
    readonly glue: string
    /** The compiled module, `rentnerpdf_wasm_bg.wasm`. */
    readonly module: string
}

export interface LocalBuild {
    /** `dist/index.js` of the root package. */
    readonly entry: string
    /** `dist/jsx-runtime.js`, exported as `@rentnerkev/pdf/jsx-runtime`. */
    readonly jsxRuntime: string
    /** The native binary for this platform (`rentnerpdf.<target>.node`). */
    readonly native: string
    /** `dist/react.js`, exported as `@rentnerkev/pdf/react` (since Phase 3). */
    readonly react?: string
    /** The WebAssembly engine from `bun run build:wasm`, when built. */
    readonly wasm?: WasmBuild
}

/**
 * The native binary that `web/src/native/loader.ts` loads on this machine,
 * `rentnerpdf.<target>.node`, or `undefined` where RentnerPDF has none.
 */
export const nativeBinaryName = (
    platform: string = process.platform,
    arch: string = process.arch,
    musl: () => boolean = linuxUsesMusl,
): string | undefined => {
    if (arch !== 'x64' && arch !== 'arm64') return undefined
    if (platform === 'win32') return `rentnerpdf.win32-${arch}-msvc.node`
    if (platform === 'linux') {
        return `rentnerpdf.linux-${arch}-${musl() ? 'musl' : 'gnu'}.node`
    }
    return undefined
}

/**
 * The local build of the checkout at `root`. Other targets' binaries in
 * web/src/native, such as a Linux cross-build on Windows, are ignored.
 */
export const localBuild = (
    root: string = repositoryRoot,
): LocalBuild | undefined => {
    const dist = join(root, 'dist')
    const wasmPkg = join(root, 'web', 'src', 'wasm', 'pkg')
    const entry = join(dist, 'index.js')
    const jsxRuntime = join(dist, 'jsx-runtime.js')
    const name = nativeBinaryName()
    const native =
        name === undefined
            ? undefined
            : join(root, 'web', 'src', 'native', name)
    if (
        !existsSync(entry) ||
        !existsSync(jsxRuntime) ||
        native === undefined ||
        !existsSync(native)
    ) {
        return undefined
    }
    const react = join(dist, 'react.js')
    const wasm: WasmBuild = {
        glue: join(wasmPkg, 'rentnerpdf_wasm.js'),
        module: join(wasmPkg, 'rentnerpdf_wasm_bg.wasm'),
    }
    return {
        entry,
        jsxRuntime,
        native,
        ...(existsSync(react) ? { react } : {}),
        ...(existsSync(wasm.glue) && existsSync(wasm.module) ? { wasm } : {}),
    }
}

export const missingBuildMessage =
    'RentnerPDF is not built; run `bun run build` in the repository root first'

export const missingWasmBuildMessage =
    'The RentnerPDF WebAssembly engine is not built; run `bun run build` and `bun run build:wasm` in the repository root first'

/**
 * Size of the local distribution with one selected engine. Native and WASM
 * builds bundle their engine in the same package as the TypeScript output.
 */
export const localInstallSize = async (
    backend: 'native' | 'wasm' = 'native',
): Promise<InstallSize> => {
    const build = localBuild()
    if (!build) throw new Error(missingBuildMessage)
    if (backend === 'wasm' && build.wasm === undefined) {
        throw new Error(missingWasmBuildMessage)
    }
    const manifest: unknown = JSON.parse(
        await readFile(join(repositoryRoot, 'package.json'), 'utf8'),
    )
    const version =
        isRecord(manifest) && typeof manifest.version === 'string'
            ? manifest.version
            : 'unknown'
    // build:ts may already have copied one or both engines into dist.
    const [dist, engine] = await Promise.all([
        directorySize(
            distDir,
            (path) =>
                path !== distWasmDir &&
                !(path.endsWith('.node') && dirname(path) === distNativeDir),
        ),
        backend === 'wasm'
            ? directorySize(wasmDir)
            : lstat(build.native).then((file) => file.size),
    ])
    return {
        bytes: dist + engine,
        packages: 1,
        version: `${version} (local build)`,
    }
}
