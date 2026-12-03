import { existsSync, readdirSync } from 'node:fs'
import { lstat, readdir, readFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { InstallSize } from './install-size.ts'

// The harness benchmarks the current checkout. `bun run build` writes dist/
// and the native binary in web/src/native. `bun run build:wasm` writes the
// WebAssembly engine in web/src/wasm/pkg.
const repositoryRoot = fileURLToPath(new URL('../../../', import.meta.url))
const distDir = join(repositoryRoot, 'dist')
const distNativeDir = join(distDir, 'native')
const distWasmDir = join(distDir, 'wasm', 'pkg')
const nativeDir = join(repositoryRoot, 'web', 'src', 'native')
const wasmDir = join(repositoryRoot, 'web', 'src', 'wasm', 'pkg')

export interface WasmBuild {
    /** The wasm-bindgen glue, `rentnerpdf_wasm.js`. */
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

export const localBuild = (): LocalBuild | undefined => {
    const entry = join(distDir, 'index.js')
    const jsxRuntime = join(distDir, 'jsx-runtime.js')
    const native = existsSync(nativeDir)
        ? readdirSync(nativeDir).find(
              (name) =>
                  name.startsWith('rentnerpdf.') && name.endsWith('.node'),
          )
        : undefined
    if (!existsSync(entry) || !existsSync(jsxRuntime) || native === undefined) {
        return undefined
    }
    const react = join(distDir, 'react.js')
    const wasm: WasmBuild = {
        glue: join(wasmDir, 'rentnerpdf_wasm.js'),
        module: join(wasmDir, 'rentnerpdf_wasm_bg.wasm'),
    }
    return {
        entry,
        jsxRuntime,
        native: join(nativeDir, native),
        ...(existsSync(react) ? { react } : {}),
        ...(existsSync(wasm.glue) && existsSync(wasm.module) ? { wasm } : {}),
    }
}

export const missingBuildMessage =
    'RentnerPDF is not built; run `bun run build` in the repository root first'

export const missingWasmBuildMessage =
    'The RentnerPDF WebAssembly engine is not built; run `bun run build` and `bun run build:wasm` in the repository root first'

const directorySize = async (
    dir: string,
    include: (path: string) => boolean = () => true,
): Promise<number> => {
    const entries = await readdir(dir, { withFileTypes: true })
    const sizes = await Promise.all(
        entries.map(async (entry) => {
            const path = join(dir, entry.name)
            if (!include(path)) return 0
            return entry.isDirectory()
                ? directorySize(path, include)
                : (await lstat(path)).size
        }),
    )
    return sizes.reduce((sum, size) => sum + size, 0)
}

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
        typeof manifest === 'object' &&
        manifest !== null &&
        'version' in manifest &&
        typeof manifest.version === 'string'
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
