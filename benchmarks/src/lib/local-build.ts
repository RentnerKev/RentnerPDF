import { existsSync, readdirSync } from 'node:fs'
import { lstat, readdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { InstallSize } from './install-size.ts'

// RentnerPDF is not published yet (publication gate), so the harness loads
// the package built in this repository: `bun run build` writes dist/ and the
// release native binary into web/src/native, `bun run build:wasm` the
// WebAssembly engine into web/src/wasm/pkg.
const repositoryRoot = fileURLToPath(new URL('../../../', import.meta.url))
const distDir = join(repositoryRoot, 'dist')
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

const directorySize = async (dir: string): Promise<number> => {
    const entries = await readdir(dir, { withFileTypes: true })
    const sizes = await Promise.all(
        entries.map(async (entry) => {
            const path = join(dir, entry.name)
            return entry.isDirectory()
                ? directorySize(path)
                : (await lstat(path)).size
        }),
    )
    return sizes.reduce((sum, size) => sum + size, 0)
}

/**
 * Size of what an install would contain: the compiled package plus the native
 * binary of this platform (shipped in a platform package), or plus the
 * WebAssembly package (glue and module). No dependencies.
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
    const binaries =
        backend === 'wasm' && build.wasm !== undefined
            ? [build.wasm.glue, build.wasm.module]
            : [build.native]
    const [dist, ...files] = await Promise.all([
        directorySize(distDir),
        ...binaries.map(async (path) => (await lstat(path)).size),
    ])
    return {
        bytes: files.reduce((sum, size) => sum + size, dist),
        packages: 2,
        version: `${version} (local build)`,
    }
}
