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
import { basename, join, relative, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { command, isMain, isRecord, parseJson } from '../lib/runtime.ts'
import {
    binaryFileName,
    checkedPackedArtifact,
    legalFiles,
    mainManifest,
    nativeTarget,
    platformManifest,
    validRootManifest,
    wasmManifest,
    wasmPackageFiles,
} from './packages.ts'
import type {
    NativeTarget,
    PackageIndexEntry,
    RootManifest,
} from './Types/packages.types.ts'
import type { PackageIdentity } from './Types/release.types.ts'
import { isPackedArtifacts } from './releaseValidation.ts'

// Stages the main, native platform and WebAssembly packages from build
// artifacts, packs them with npm and writes packages/index.json.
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
    if (!nativeDirectory) throw new Error('--native <directory> is required')
    return {
        nativeDirectory: resolve(nativeDirectory),
        wasmDirectory: value('--wasm') ? resolve(value('--wasm')!) : undefined,
        outDirectory: resolve(root, outDirectory),
        requireAll: args.includes('--require-all'),
    }
}

function findFiles(directory: string, pattern: RegExp): string[] {
    return readdirSync(directory, { withFileTypes: true, recursive: true })
        .filter((entry) => entry.isFile() && pattern.test(entry.name))
        .map((entry) => join(entry.parentPath, entry.name))
}

function stageDirectory(outDirectory: string, name: string): string {
    const directory = join(
        outDirectory,
        'stage',
        name.replace('@rentnerkev/', ''),
    )
    mkdirSync(directory, { recursive: true })
    return directory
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
    const manifest: RootManifest = raw
    if (!existsSync(join(root, 'dist/index.js')))
        throw new Error('Run bun run build:ts before assembling packages')

    const binaries = new Map(
        findFiles(options.nativeDirectory, /^rentnerpdf\..+\.node$/).map(
            (path) => [basename(path), path],
        ),
    )
    const targets: NativeTarget[] = []
    for (const triple of manifest.napi.targets) {
        const target = nativeTarget(triple)
        if (binaries.has(binaryFileName(manifest, target))) targets.push(target)
        else if (options.requireAll)
            throw new Error(`Missing native binary for ${target.name}`)
    }
    if (targets.length === 0) throw new Error('No native binaries found')

    rmSync(options.outDirectory, { recursive: true, force: true })
    const tarballs = join(options.outDirectory, 'tarballs')
    mkdirSync(tarballs, { recursive: true })
    const staged: Record<string, unknown>[] = []

    for (const target of targets) {
        const platform = platformManifest(manifest, target)
        const directory = stageDirectory(
            options.outDirectory,
            String(platform.name),
        )
        const binary = binaryFileName(manifest, target)
        copyFileSync(binaries.get(binary)!, join(directory, binary))
        for (const file of legalFiles)
            copyFileSync(join(root, file), join(directory, file))
        writeManifest(directory, platform)
        staged.push(platform)
    }

    const main = mainManifest(raw, manifest, targets)
    const mainDirectory = stageDirectory(options.outDirectory, manifest.name)
    for (const file of ['README.md', ...legalFiles])
        copyFileSync(join(root, file), join(mainDirectory, file))
    cpSync(join(root, 'dist'), join(mainDirectory, 'dist'), { recursive: true })
    writeManifest(mainDirectory, main)
    staged.push(main)

    if (options.wasmDirectory) {
        const wasm = wasmManifest(manifest)
        const directory = stageDirectory(
            options.outDirectory,
            String(wasm.name),
        )
        for (const file of wasmPackageFiles()) {
            const source = findFiles(
                options.wasmDirectory,
                new RegExp(`^${file.replaceAll('.', '\\.')}$`),
            )
            if (source.length !== 1)
                throw new Error(`Missing WebAssembly output ${file}`)
            copyFileSync(source[0]!, join(directory, file))
        }
        for (const file of legalFiles)
            copyFileSync(join(root, file), join(directory, file))
        writeManifest(directory, wasm)
        staged.push(wasm)
    } else if (options.requireAll) {
        throw new Error('Missing --wasm output')
    }

    const index: PackageIndexEntry[] = staged.map((entry) => {
        const name = String(entry.name)
        const version = String(entry.version)
        const file = pack(
            stageDirectory(options.outDirectory, name),
            tarballs,
            { name, version },
        )
        return { name, version, file, manifest: entry }
    })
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
