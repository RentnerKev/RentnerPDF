import {
    copyFileSync,
    cpSync,
    existsSync,
    mkdirSync,
    readFileSync,
    readdirSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { basename, dirname, join, relative, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { wasmTarget } from '../../../scripts/engine-inputs.ts'
import { command, isMain, isRecord, parseJson } from '../lib/runtime.ts'
import { appendEngineNotices } from './engine-notices.ts'
import {
    binaryFileName,
    checkedPackedArtifact,
    documentationFiles,
    legalFiles,
    nativeTarget,
    releasePackageManifest,
    thirdPartyNoticesFile,
    validRootManifest,
    wasmFiles,
} from './packages.ts'
import type { PackageIndexEntry } from './Types/packages.types.ts'
import type { PackageIdentity } from './Types/release.types.ts'
import { isPackedArtifacts } from './releaseValidation.ts'

// Assembles a single npm tarball with the built engines and writes packages/index.json.
// It never publishes: publication is a separate, maintainer-approved step.

interface Options {
    nativeDirectory: string
    wasmDirectory?: string
    outDirectory: string
    requireAll: boolean
}

const root = fileURLToPath(new URL('../../../', import.meta.url))

function parseOptions(args: readonly string[]): Options {
    const value = (flag: string): string | undefined => {
        const index = args.indexOf(flag)
        return index === -1 ? undefined : args[index + 1]
    }
    const nativeDirectory = value('--native')
    const outDirectory = value('--out') ?? 'packages'
    const defaultWasm = join(root, 'web/src/wasm/pkg')
    const wasmDirectory = value('--wasm')
    if (!nativeDirectory) throw new Error('--native <directory> is required')
    return {
        nativeDirectory: resolve(nativeDirectory),
        wasmDirectory: wasmDirectory
            ? resolve(wasmDirectory)
            : existsSync(defaultWasm)
              ? defaultWasm
              : undefined,
        outDirectory: resolve(root, outDirectory),
        requireAll: args.includes('--require-all'),
    }
}

function findFiles(directory: string, pattern: RegExp): string[] {
    return readdirSync(directory, { withFileTypes: true, recursive: true })
        .filter((entry) => entry.isFile() && pattern.test(entry.name))
        .map((entry) => join(entry.parentPath, entry.name))
}

function writeManifest(
    directory: string,
    manifest: Record<string, unknown>,
): void {
    writeFileSync(
        join(directory, 'package.json'),
        `${JSON.stringify(manifest, null, 4)}\n`,
    )
}

function pack(
    directory: string,
    destination: string,
    identity: PackageIdentity,
): string {
    const result = parseJson(
        command('npm', [
            'pack',
            directory,
            '--pack-destination',
            destination,
            '--ignore-scripts',
            '--json',
        ]),
        isPackedArtifacts,
    )
    return checkedPackedArtifact(result, identity).filename
}

function assertInside(parent: string, child: string): void {
    const path = relative(parent, child)
    if (!path || path.startsWith('..') || path.includes(`..${sep}`))
        throw new Error('Output directory must be inside the repository')
}

export function assemblePackages(options: Options): PackageIndexEntry[] {
    assertInside(root, options.outDirectory)
    const raw: unknown = JSON.parse(
        readFileSync(join(root, 'package.json'), 'utf8'),
    )
    if (!isRecord(raw) || !validRootManifest(raw))
        throw new Error('Unexpected root package.json')
    const manifest = releasePackageManifest(raw)
    const dist = join(root, 'dist')
    if (!existsSync(join(dist, 'index.js')))
        throw new Error('Run bun run build:ts before assembling packages')

    const nativeFiles = findFiles(
        options.nativeDirectory,
        /^rentnerpdf\..+\.node$/,
    )
    const binaries = new Map(nativeFiles.map((path) => [basename(path), path]))
    if (binaries.size !== nativeFiles.length)
        throw new Error('Duplicate native build output')
    const bundledBinaries = raw.napi.targets.flatMap((triple) => {
        const target = nativeTarget(triple)
        const file = binaryFileName(raw, target)
        const source = binaries.get(file)
        if (source) return [{ file, source, triple }]
        if (options.requireAll)
            throw new Error(`Missing native binary for ${target.name}`)
        return []
    })
    const wasmDirectory = options.wasmDirectory
    if (!wasmDirectory && options.requireAll)
        throw new Error('Missing --wasm output')
    const wasmOutputs = wasmDirectory ? findFiles(wasmDirectory, /./) : []
    const bundledWasm = wasmDirectory
        ? wasmFiles.map((file) => {
              const matches = wasmOutputs.filter(
                  (path) => basename(path) === file,
              )
              if (matches.length !== 1)
                  throw new Error(
                      `Expected exactly one WebAssembly output ${file}`,
                  )
              return { file, source: matches[0]! }
          })
        : []
    if (bundledBinaries.length + bundledWasm.length === 0)
        throw new Error(
            'Build a native or WebAssembly engine before assembling the package',
        )
    if (bundledWasm.length === 0) {
        if (!isRecord(manifest.exports))
            throw new Error('Expected a package export map')
        const { './wasm-binary': _wasmBinary, ...exports } = manifest.exports
        manifest.exports = exports
        console.warn(
            'Omitting ./wasm-binary from the local native-only tarball',
        )
    }

    rmSync(options.outDirectory, { recursive: true, force: true })
    const tarballs = join(options.outDirectory, 'tarballs')
    mkdirSync(tarballs, { recursive: true })
    const directory = join(options.outDirectory, 'stage', 'pdf')
    mkdirSync(directory, { recursive: true })
    for (const file of [...documentationFiles, ...legalFiles]) {
        if (file === thirdPartyNoticesFile) continue
        mkdirSync(dirname(join(directory, file)), { recursive: true })
        copyFileSync(join(root, file), join(directory, file))
    }
    cpSync(dist, join(directory, 'dist'), {
        recursive: true,
        // Engines come exclusively from the inputs selected for this tarball.
        filter: (source) =>
            !source.endsWith('.node') &&
            relative(dist, source) !== join('wasm', 'pkg'),
    })
    const engines = bundledBinaries.map(({ file, source, triple }) => {
        const binary = join(directory, 'dist/native', file)
        copyFileSync(source, binary)
        return { target: triple, binary, inputsDirectory: dirname(source) }
    })
    if (bundledWasm.length > 0) {
        const wasm = join(directory, 'dist/wasm/pkg')
        mkdirSync(wasm, { recursive: true })
        for (const { file, source } of bundledWasm) {
            const binary = join(wasm, file)
            copyFileSync(source, binary)
            if (file.endsWith('.wasm'))
                engines.push({
                    target: wasmTarget,
                    binary,
                    inputsDirectory: dirname(source),
                })
        }
    }
    const notices = appendEngineNotices(
        readFileSync(join(root, thirdPartyNoticesFile), 'utf8'),
        join(root, 'core'),
        engines,
        options.requireAll,
    )
    writeFileSync(join(directory, thirdPartyNoticesFile), notices)
    writeManifest(directory, manifest)
    const { name, version } = raw
    const file = pack(directory, tarballs, { name, version })
    const index: PackageIndexEntry[] = [{ name, version, file, manifest }]
    writeFileSync(
        join(options.outDirectory, 'index.json'),
        `${JSON.stringify(index, null, 4)}\n`,
    )
    return index
}

if (isMain(import.meta.url)) {
    const index = assemblePackages(parseOptions(process.argv.slice(2)))
    for (const entry of index)
        console.log(`${entry.name}@${entry.version} -> ${entry.file}`)
}
