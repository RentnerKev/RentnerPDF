import { createHash } from 'node:crypto'
import {
    closeSync,
    fstatSync,
    lstatSync,
    openSync,
    readFileSync,
    readdirSync,
    writeFileSync,
} from 'node:fs'
import { join, resolve } from 'node:path'
import { isDeepStrictEqual } from 'node:util'
import {
    browserTarget,
    invoiceTarget,
    viewerTargets,
    wasmTarget,
} from '../../../scripts/engine-inputs.ts'
import { readRegularDescriptor, readRegularFile } from '../lib/regular-file.ts'
import { command, isMain, isRecord, parseJson } from '../lib/runtime.ts'
import { verifyEngineNotices } from './engine-notices.ts'
import type { ReleaseArtifact } from './Types/registry.types.ts'
import {
    binaryFileName,
    nativeTarget,
    validPackageIndex,
    validRootManifest,
    wasmFiles,
} from '../../../scripts/package-targets.ts'
import {
    documentationFiles,
    legalFiles,
    maxTarballBytes,
    nativePackageManifest,
    releasePackageManifest,
    thirdPartyNoticesFile,
} from './packages.ts'

const receiptName = 'verification.json'
const fontFiles = [
    'NotoSans-Regular.ttf',
    'NotoSans-Italic.ttf',
    'NotoSans-Bold.ttf',
    'NotoSans-BoldItalic.ttf',
    'OFL.txt',
    'sources.json',
    // The PDF viewer's substitutes for the standard fonts.
    'FoxitSans.pfb',
    'FoxitSansBold.pfb',
    'FoxitSansItalic.pfb',
    'FoxitSansBoldItalic.pfb',
    'FoxitFixed.pfb',
    'FoxitFixedBold.pfb',
    'FoxitFixedItalic.pfb',
    'FoxitFixedBoldItalic.pfb',
    'FoxitSerif.pfb',
    'FoxitSerifBold.pfb',
    'FoxitSerifItalic.pfb',
    'FoxitSerifBoldItalic.pfb',
    'FoxitSymbol.pfb',
    'FoxitDingbats.pfb',
    'LICENSE_FOXIT',
    'foxit-sources.json',
]

function readArtifact(path: string, maxBytes: number): Buffer {
    const limits = { minBytes: 1, maxBytes }
    if (process.platform !== 'win32') return readRegularFile(path, limits)
    // Windows supports local dry runs. The protected jobs use O_NOFOLLOW on Linux.
    const descriptor = openSync(path, 'r')
    try {
        const opened = fstatSync(descriptor, { bigint: true })
        const named = lstatSync(path, { bigint: true })
        if (
            !named.isFile() ||
            opened.dev !== named.dev ||
            opened.ino !== named.ino
        )
            throw new Error(
                'Expected a regular release artifact at its original path',
            )
        return readRegularDescriptor(descriptor, limits)
    } finally {
        closeSync(descriptor)
    }
}

function artifactIntegrity(bytes: Buffer): string {
    return `sha512-${createHash('sha512').update(bytes).digest('base64')}`
}

function exportFiles(value: unknown): string[] {
    if (typeof value === 'string') {
        if (
            !/^\.\/(?:dist\/[\w./-]+|package\.json)$/.test(value) ||
            value
                .slice(2)
                .split('/')
                .some((part) => !part || part === '.' || part === '..')
        )
            throw new Error('Invalid npm export file path')
        return [value.slice(2)]
    }
    if (isRecord(value) && Object.keys(value).length > 0)
        return Object.values(value).flatMap(exportFiles)
    throw new Error('Expected explicit file targets in npm package exports')
}

function verifyTarball(
    tarball: string,
    manifest: Record<string, unknown>,
    engineFiles: readonly string[],
    engineTargets: readonly string[],
    main: boolean,
): void {
    // List and inspect the archive as data, without unpacking it to the runner.
    const paths = command('tar', ['-tzf', tarball]).split(/\r?\n/)
    const details = command('tar', ['-tzvf', tarball]).split(/\r?\n/)
    const files = manifest.files
    if (!isFileList(files)) throw new Error('Invalid npm manifest file list')
    const allowed = [
        'package.json',
        ...legalFiles,
        ...(main ? documentationFiles : []),
        ...files,
    ]
    if (
        paths.length !== details.length ||
        new Set(paths).size !== paths.length ||
        details.some((line) => !line.startsWith('-')) ||
        paths.some((path) => {
            if (
                !/^package\/[\w./-]+$/.test(path) ||
                path
                    .split('/')
                    .some(
                        (part) => part === '' || part === '.' || part === '..',
                    )
            )
                return true
            const file = path.slice('package/'.length)
            if (file.endsWith('.node') || file.startsWith('dist/wasm/pkg/'))
                return !engineFiles.includes(file)
            return (
                !allowed.includes(file) &&
                !(files.includes('dist') && file.startsWith('dist/'))
            )
        })
    )
        throw new Error('Unexpected files in npm tarball')
    const requiredFiles = new Set([
        ...allowed.filter((file) => file !== 'dist'),
        ...(main ? exportFiles(manifest.exports) : []),
        ...(main ? fontFiles.map((file) => `dist/fonts/${file}`) : []),
        ...(main ? ['dist/native/binding.generated.d.ts'] : []),
        ...engineFiles,
    ])
    const packagedPaths = new Set(paths)
    for (const file of requiredFiles)
        if (!packagedPaths.has(`package/${file}`))
            throw new Error(`Missing release package file ${file}`)
    const packed = parseJson(
        command('tar', ['-xOzf', tarball, 'package/package.json']),
        isRecord,
    )
    if (!isDeepStrictEqual(packed, manifest))
        throw new Error(
            'Packed manifest differs from the committed package configuration',
        )
    const license = readFileSync(
        new URL('../../../LICENSE', import.meta.url),
        'utf8',
    ).trim()
    if (command('tar', ['-xOzf', tarball, 'package/LICENSE']) !== license)
        throw new Error('Packaged license differs from the project license')
    verifyEngineNotices(
        command('tar', ['-xOzf', tarball, `package/${thirdPartyNoticesFile}`]),
        readFileSync(
            new URL(`../../../${thirdPartyNoticesFile}`, import.meta.url),
            'utf8',
        ),
        engineTargets,
    )
}

function isFileList(value: unknown): value is string[] {
    return (
        Array.isArray(value) && value.every((file) => typeof file === 'string')
    )
}

export function inspectReleaseArtifacts(
    directory: string,
    commit: string,
    manifest: Record<string, unknown>,
) {
    if (!/^[a-f0-9]{40}$/.test(commit))
        throw new Error(
            'Expected an exact Git commit for the release artifacts',
        )
    const tarballs = join(directory, 'tarballs')
    if (
        !lstatSync(directory).isDirectory() ||
        !lstatSync(tarballs).isDirectory()
    )
        throw new Error('Invalid release artifact directory')
    const indexBytes = readArtifact(join(directory, 'index.json'), 256 * 1024)
    const entries = parseJson(indexBytes.toString('utf8'), validPackageIndex)
    if (!validRootManifest(manifest))
        throw new Error('Missing release package identity')
    const expected = [
        {
            manifest: releasePackageManifest(manifest),
            name: manifest.name,
            engineFiles: wasmFiles.map((file) => `dist/wasm/pkg/${file}`),
            targets: [
                wasmTarget,
                browserTarget,
                ...viewerTargets,
                invoiceTarget,
            ],
        },
        ...manifest.native.targets.map((triple) => {
            const target = nativeTarget(triple)
            const platform = nativePackageManifest(manifest, target)
            return {
                manifest: platform,
                name: platform.name,
                engineFiles: [binaryFileName(manifest, target)],
                targets: [triple],
            }
        }),
    ]
    if (
        entries.length !== expected.length ||
        readdirSync(tarballs).length !== expected.length
    )
        throw new Error('Expected the main package and all six native tarballs')
    const packages: ReleaseArtifact[] = expected.map((pkg) => {
        const entry = entries.find(({ name }) => name === pkg.name)
        if (
            !entry ||
            entry.version !== manifest.version ||
            !isDeepStrictEqual(entry.manifest, pkg.manifest)
        )
            throw new Error(`Invalid package index entry for ${pkg.name}`)
        const tarball = resolve(tarballs, entry.file)
        const integrity = artifactIntegrity(
            readArtifact(tarball, maxTarballBytes),
        )
        verifyTarball(
            tarball,
            pkg.manifest,
            pkg.engineFiles,
            pkg.targets,
            pkg.name === manifest.name,
        )
        return { name: entry.name, version: entry.version, integrity, tarball }
    })
    const indexSha256 = createHash('sha256').update(indexBytes).digest('hex')
    return {
        packages,
        receipt: {
            commit,
            indexSha256,
            packages: packages.map(({ name, version, integrity }) => ({
                name,
                version,
                integrity,
            })),
        },
    }
}

export function verifyReleaseArtifacts(
    directory: string,
    commit: string,
    manifest: Record<string, unknown>,
): ReleaseArtifact[] {
    const { packages, receipt } = inspectReleaseArtifacts(
        directory,
        commit,
        manifest,
    )
    const recorded: unknown = JSON.parse(
        readArtifact(join(directory, receiptName), 16 * 1024).toString('utf8'),
    )
    if (!isDeepStrictEqual(recorded, receipt))
        throw new Error(
            'Release commit, package index, or tarball integrity differs from the tested artifact',
        )
    return packages
}

if (isMain(import.meta.url)) {
    const directory = resolve(process.argv[2] ?? 'packages')
    const commit = command('git', ['rev-parse', 'HEAD'])
    const manifest = parseJson(
        command('git', ['show', 'HEAD:package.json']),
        isRecord,
    )
    if (process.argv[3] === '--record') {
        const { receipt } = inspectReleaseArtifacts(directory, commit, manifest)
        writeFileSync(
            join(directory, receiptName),
            `${JSON.stringify(receipt, null, 4)}\n`,
            { flag: 'wx' },
        )
    } else {
        verifyReleaseArtifacts(directory, commit, manifest)
    }
    console.log(`Verified all seven npm tarballs for ${commit}`)
}
