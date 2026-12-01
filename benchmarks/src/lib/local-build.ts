import { existsSync, readdirSync } from 'node:fs'
import { lstat, readdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import type { InstallSize } from './install-size.ts'

// RentnerPDF is not published yet (publication gate), so the harness loads
// the package built in this repository: `bun run build` writes dist/ and the
// release native binary into web/src/native.
const repositoryRoot = fileURLToPath(new URL('../../../', import.meta.url))
const distDir = join(repositoryRoot, 'dist')
const nativeDir = join(repositoryRoot, 'web', 'src', 'native')

export interface LocalBuild {
    /** `dist/index.js` of the root package. */
    readonly entry: string
    /** `dist/jsx-runtime.js`, exported as `@rentnerkev/pdf/jsx-runtime`. */
    readonly jsxRuntime: string
    /** The native binary for this platform (`rentnerpdf.<target>.node`). */
    readonly native: string
    /** `dist/react.js`, exported as `@rentnerkev/pdf/react` (since Phase 3). */
    readonly react?: string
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
    return {
        entry,
        jsxRuntime,
        native: join(nativeDir, native),
        ...(existsSync(react) ? { react } : {}),
    }
}

export const missingBuildMessage =
    'RentnerPDF is not built; run `bun run build` in the repository root first'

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
 * binary of this platform (shipped in a platform package). No dependencies.
 */
export const localInstallSize = async (): Promise<InstallSize> => {
    const build = localBuild()
    if (!build) throw new Error(missingBuildMessage)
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
    const [dist, native] = await Promise.all([
        directorySize(distDir),
        lstat(build.native),
    ])
    return {
        bytes: dist + native.size,
        packages: 2,
        version: `${version} (local build)`,
    }
}
