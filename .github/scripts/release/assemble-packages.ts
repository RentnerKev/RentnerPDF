import {
    chmodSync,
    copyFileSync,
    cpSync,
    existsSync,
    mkdirSync,
    readFileSync,
    readdirSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import nodePath, { basename, dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { wasmTarget } from '../../../scripts/engine-inputs.ts'
import { flagValue } from '../../../scripts/lib/args.ts'
import { command, isMain, isRecord, parseJson } from '../lib/runtime.ts'
import { appendEngineNotices } from './engine-notices.ts'
import {
    binaryFileName,
    nativeTarget,
    validRootManifest,
    wasmFiles,
} from '../../../scripts/package-targets.ts'
import {
    checkedPackedArtifact,
    documentationFiles,
    legalFiles,
    nativePackageManifest,
    packedArtifacts,
    releasePackageManifest,
    thirdPartyNoticesFile,
} from './packages.ts'
import type {
    PackageIndexEntry,
    RootManifest,
} from '../../../scripts/Types/package-targets.types.ts'
import type { PackageIdentity } from './Types/release.types.ts'
import { isNpmPackOutput } from './release-validation.ts'

// Assembles the JavaScript/WASM and available platform packages into one index.
// It never publishes: publication is a separate, maintainer-approved step.

interface Options {
    nativeDirectory: string
    wasmDirectory?: string
    outDirectory: string
    requireAll: boolean
}

const root = fileURLToPath(new URL('../../../', import.meta.url))

function parseOptions(args: readonly string[]): Options {
    const nativeDirectory = flagValue(args, '--native')
    const outDirectory = flagValue(args, '--out') ?? 'packages'
    const defaultWasm = join(root, 'web/src/wasm/pkg')
    const wasmDirectory = flagValue(args, '--wasm')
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
    const output = parseJson(
        command('npm', [
            'pack',
            directory,
            '--pack-destination',
            destination,
            '--ignore-scripts',
            '--json',
        ]),
        isNpmPackOutput,
    )
    return checkedPackedArtifact(packedArtifacts(output), identity).filename
}

/**
 * Throws unless `child` lies strictly inside `parent`. On Windows, `relative`
 * returns the absolute target for another drive or a UNC share.
 */
export function assertInside(
    parent: string,
    child: string,
    paths: typeof nodePath = nodePath,
): void {
    const inside = paths.relative(parent, child)
    if (
        !inside ||
        paths.isAbsolute(inside) ||
        inside.startsWith('..') ||
        inside.includes(`..${paths.sep}`)
    )
        throw new Error('Output directory must be inside the repository')
}

/**
 * Copies an engine with a fixed mode. Linkers mark their output as executable
 * and downloaded build artifacts are not, and npm packs the mode.
 */
export function copyEngine(source: string, destination: string): void {
    copyFileSync(source, destination)
    chmodSync(destination, 0o644)
}

/** Entries that only an earlier run of this script leaves in its output. */
const outputMarkers: ReadonlySet<string> = new Set([
    'index.json',
    'stage',
    'tarballs',
])

/**
 * Throws unless the output directory is missing, empty or an earlier output
 * of this script, so the recursive delete never removes other content.
 */
export function assertReplaceable(directory: string): void {
    if (!existsSync(directory)) return
    const entries = readdirSync(directory)
    if (
        entries.length > 0 &&
        !entries.some((entry) => outputMarkers.has(entry))
    )
        throw new Error(
            `Refusing to replace ${directory}: it is not an earlier package output`,
        )
}

function assemblePackages(options: Options): PackageIndexEntry[] {
    assertInside(root, options.outDirectory)
    assertReplaceable(options.outDirectory)
    const raw: unknown = JSON.parse(
        readFileSync(join(root, 'package.json'), 'utf8'),
    )
    if (!isRecord(raw) || !validRootManifest(raw))
        throw new Error('Unexpected root package.json')
    const manifest = releasePackageManifest(raw)
    const dist = join(root, 'dist')
    if (!existsSync(join(dist, 'index.js')))
        throw new Error('Run bun run build:ts before assembling packages')

    const bundledBinaries = selectNativeInputs(
        raw,
        findFiles(
            options.nativeDirectory,
            options.requireAll ? /\.node$/ : /^rentnerpdf\..+\.node$/,
        ),
        options.requireAll,
    )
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
        const {
            './wasm-binary': _wasmBinary,
            './viewer/wasm-binary': _viewerBinary,
            ...exports
        } = manifest.exports
        manifest.exports = exports
        console.warn(
            'Omitting ./wasm-binary and ./viewer/wasm-binary from the local native-only tarball',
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
    const manual = readFileSync(join(root, thirdPartyNoticesFile), 'utf8')
    const core = join(root, 'core')
    const writeNotices = (
        stage: string,
        engines: Parameters<typeof appendEngineNotices>[2],
    ) => {
        const notices = appendEngineNotices(
            manual,
            core,
            engines,
            options.requireAll,
        )
        writeFileSync(join(stage, thirdPartyNoticesFile), notices)
    }
    if (bundledWasm.length > 0) {
        const wasm = join(directory, 'dist/wasm/pkg')
        mkdirSync(wasm, { recursive: true })
        const engines = []
        for (const { file, source } of bundledWasm) {
            const binary = join(wasm, file)
            copyEngine(source, binary)
            if (file.endsWith('.wasm'))
                engines.push({
                    target: wasmTarget,
                    binary,
                    inputsDirectory: dirname(source),
                })
        }
        writeNotices(directory, engines)
    } else writeFileSync(join(directory, thirdPartyNoticesFile), manual)
    writeManifest(directory, manifest)
    const { name, version } = raw
    const file = pack(directory, tarballs, { name, version })
    const index: PackageIndexEntry[] = [{ name, version, file, manifest }]
    for (const { file: binaryName, source, target } of bundledBinaries) {
        const platform = nativePackageManifest(raw, target)
        const stage = join(options.outDirectory, 'stage', `pdf-${target.name}`)
        mkdirSync(stage)
        const binary = join(stage, binaryName)
        copyEngine(source, binary)
        copyFileSync(join(root, 'LICENSE'), join(stage, 'LICENSE'))
        writeNotices(stage, [
            { target: target.triple, binary, inputsDirectory: dirname(source) },
        ])
        writeManifest(stage, platform)
        index.push({
            name: platform.name,
            version,
            file: pack(stage, tarballs, platform),
            manifest: platform,
        })
    }
    writeFileSync(
        join(options.outDirectory, 'index.json'),
        `${JSON.stringify(index, null, 4)}\n`,
    )
    return index
}

export function selectNativeInputs(
    rootManifest: RootManifest,
    paths: readonly string[],
    requireAll: boolean,
) {
    const binaries = new Map(paths.map((path) => [basename(path), path]))
    if (binaries.size !== paths.length)
        throw new Error('Duplicate native build output')
    const selected = rootManifest.native.targets.flatMap((triple) => {
        const target = nativeTarget(triple)
        const file = binaryFileName(rootManifest, target)
        const source = binaries.get(file)
        if (source) return [{ file, source, target }]
        if (requireAll)
            throw new Error(`Missing native binary for ${target.name}`)
        return []
    })
    if (requireAll && binaries.size !== selected.length)
        throw new Error('Unexpected native build output')
    return selected
}

if (isMain(import.meta.url)) {
    const index = assemblePackages(parseOptions(process.argv.slice(2)))
    for (const entry of index)
        console.log(`${entry.name}@${entry.version} -> ${entry.file}`)
}
