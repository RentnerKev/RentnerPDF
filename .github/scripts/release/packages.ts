import { isRecord } from '../lib/runtime.ts'
import { basename } from 'node:path'
import {
    imagesBinary,
    invoiceBinary,
    layoutBinary,
    securityBinary,
    viewerBinary,
    writerBinary,
} from '../../../scripts/engine-inputs.ts'
import type {
    NpmPackOutput,
    PackageIdentity,
    PackedArtifact,
} from './Types/release.types.ts'
import type {
    NativeTarget,
    PackageIndexEntry,
    RootManifest,
} from './Types/packages.types.ts'

export const nativeTargets: readonly NativeTarget[] = [
    {
        triple: 'x86_64-pc-windows-msvc',
        name: 'win32-x64-msvc',
        os: 'win32',
        cpu: 'x64',
    },
    {
        triple: 'aarch64-pc-windows-msvc',
        name: 'win32-arm64-msvc',
        os: 'win32',
        cpu: 'arm64',
    },
    {
        triple: 'x86_64-unknown-linux-gnu',
        name: 'linux-x64-gnu',
        os: 'linux',
        cpu: 'x64',
        libc: 'glibc',
    },
    {
        triple: 'x86_64-unknown-linux-musl',
        name: 'linux-x64-musl',
        os: 'linux',
        cpu: 'x64',
        libc: 'musl',
    },
    {
        triple: 'aarch64-unknown-linux-gnu',
        name: 'linux-arm64-gnu',
        os: 'linux',
        cpu: 'arm64',
        libc: 'glibc',
    },
    {
        triple: 'aarch64-unknown-linux-musl',
        name: 'linux-arm64-musl',
        os: 'linux',
        cpu: 'arm64',
        libc: 'musl',
    },
]

/** WebAssembly runtime files produced by `bun run build:wasm`. */
export const engineWasmFiles = [
    'rentnerpdf_wasm.js',
    'rentnerpdf_wasm_bg.wasm',
] as const
export const viewerWasmFiles = [
    'rentnerpdf_viewer.js',
    viewerBinary,
    layoutBinary,
    imagesBinary,
    securityBinary,
    writerBinary,
] as const
/** The invoice module of `readXmlInvoice()` and `validateXmlInvoice()`, loaded on first use. */
export const invoiceWasmFiles = [invoiceBinary] as const
export const wasmFiles = [
    ...engineWasmFiles,
    ...viewerWasmFiles,
    ...invoiceWasmFiles,
] as const
const packageVersion = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/

export const npmPackageName = '@rentnerkev/pdf'
export const maxTarballBytes = 64 * 1024 * 1024

function nativePackageName(target: NativeTarget): string {
    return `${npmPackageName}-${target.name}`
}

export const releasePackageNames = [
    npmPackageName,
    ...nativeTargets.map(nativePackageName),
]

/**
 * License files every package ships: the project license and the notices for
 * third-party material compiled into the engine (Tailwind's default theme).
 */
export const thirdPartyNoticesFile = 'THIRD_PARTY_NOTICES.md'
export const legalFiles = ['LICENSE', thirdPartyNoticesFile] as const

/**
 * The main package includes the guides used by `/ai` and the README banner.
 */
export const documentationFiles = [
    'README.md',
    'banner.svg',
    'docs/usage.md',
] as const

export function nativeTarget(triple: string): NativeTarget {
    const target = nativeTargets.find((entry) => entry.triple === triple)
    if (!target) throw new Error(`Unsupported native target ${triple}`)
    return target
}

export function nativeTargetByName(name: string): NativeTarget {
    const target = nativeTargets.find((entry) => entry.name === name)
    if (!target) throw new Error(`Unsupported native target ${name}`)
    return target
}

/** Native package platform name of the running host (glibc assumed on Linux). */
export function hostTargetName(
    platform: string = process.platform,
    arch: string = process.arch,
    musl = false,
): string {
    const libc = musl ? 'musl' : 'glibc'
    const target = nativeTargets.find(
        (entry) =>
            entry.os === platform &&
            entry.cpu === arch &&
            (entry.libc === undefined || entry.libc === libc),
    )
    if (!target) throw new Error(`Unsupported host ${platform}-${arch}`)
    return target.name
}

export function binaryFileName(
    root: RootManifest,
    target: NativeTarget,
): string {
    return `${root.native.binaryName}.${target.name}.node`
}

/** The file name of the native addon of any target (`binaryFileName`). */
export const nativeBindingFile = /^rentnerpdf\.[\w-]+\.node$/

export function validRootManifest(value: unknown): value is RootManifest {
    if (!isRecord(value) || !isRecord(value.native)) return false
    const { native } = value
    return (
        value.name === npmPackageName &&
        typeof value.version === 'string' &&
        packageVersion.test(value.version) &&
        typeof value.description === 'string' &&
        value.license === 'MIT' &&
        isRecord(value.repository) &&
        value.repository.type === 'git' &&
        value.repository.url ===
            'git+https://github.com/RentnerKev/RentnerPDF.git' &&
        typeof value.homepage === 'string' &&
        isRecord(value.bugs) &&
        isRecord(value.publishConfig) &&
        native.binaryName === 'rentnerpdf' &&
        Array.isArray(native.targets) &&
        native.targets.length > 0 &&
        native.targets.every(
            (triple) =>
                typeof triple === 'string' &&
                nativeTargets.some((entry) => entry.triple === triple),
        )
    )
}

/** Publishable manifest derived from the private source manifest. */
export function releasePackageManifest(
    raw: Record<string, unknown>,
): Record<string, unknown> {
    if (
        !validRootManifest(raw) ||
        raw.private !== true ||
        raw.publishConfig.access !== 'public' ||
        raw.publishConfig.registry !== 'https://registry.npmjs.org' ||
        new Set(raw.native.targets).size !== nativeTargets.length ||
        raw.native.targets.length !== nativeTargets.length
    )
        throw new Error(
            'Expected the private source manifest and all native targets',
        )
    for (const field of ['dependencies', 'peerDependencies']) {
        const dependencies = raw[field]
        if (
            isRecord(dependencies) &&
            Object.keys(dependencies).some((name) =>
                name.startsWith(`${npmPackageName}-`),
            )
        )
            throw new Error(
                'Platform dependencies are generated only for the published manifest',
            )
    }
    if (
        raw.optionalDependencies !== undefined &&
        (!isRecord(raw.optionalDependencies) ||
            Object.keys(raw.optionalDependencies).length > 0)
    )
        throw new Error(
            'Platform dependencies are generated only for the published manifest',
        )
    const {
        private: _private,
        scripts: _scripts,
        devDependencies: _devDependencies,
        native: _native,
        packageManager: _packageManager,
        workspaces: _workspaces,
        ...published
    } = raw
    const optionalDependencies = Object.fromEntries(
        nativeTargets.map((target) => [nativePackageName(target), raw.version]),
    )
    return { ...published, optionalDependencies }
}

export function nativePackageManifest(
    root: RootManifest,
    target: NativeTarget,
) {
    const binary = binaryFileName(root, target)
    return {
        name: nativePackageName(target),
        version: root.version,
        description: `RentnerPDF native engine for ${target.name}`,
        license: root.license,
        repository: root.repository,
        publishConfig: root.publishConfig,
        main: binary,
        files: [binary, ...legalFiles],
        os: [target.os],
        cpu: [target.cpu],
        ...(target.libc ? { libc: [target.libc] } : {}),
    }
}

export function validPackageIndex(
    value: unknown,
): value is PackageIndexEntry[] {
    return (
        Array.isArray(value) &&
        value.length > 0 &&
        value.length <= releasePackageNames.length &&
        value.every(
            (entry) =>
                isRecord(entry) &&
                typeof entry.name === 'string' &&
                releasePackageNames.includes(entry.name) &&
                typeof entry.version === 'string' &&
                packageVersion.test(entry.version) &&
                typeof entry.file === 'string' &&
                entry.file ===
                    `${entry.name.slice(1).replace('/', '-')}-${entry.version}.tgz` &&
                isRecord(entry.manifest) &&
                entry.manifest.name === entry.name &&
                entry.manifest.version === entry.version,
        ) &&
        value.some((entry) => entry.name === npmPackageName) &&
        new Set(value.map((entry) => entry.name)).size === value.length &&
        new Set(value.map((entry) => entry.version)).size === 1
    )
}

export function packedArtifacts(output: NpmPackOutput): PackedArtifact[] {
    return Array.isArray(output) ? output : Object.values(output)
}

export function checkedPackedArtifact(
    packs: PackedArtifact[],
    expected: PackageIdentity,
): PackedArtifact {
    const [pack] = packs
    if (
        packs.length !== 1 ||
        !pack ||
        pack.name !== expected.name ||
        pack.version !== expected.version ||
        basename(pack.filename) !== pack.filename ||
        !pack.filename.endsWith('.tgz')
    )
        throw new Error('Invalid packed artifact')
    if (
        pack.files.some((file) =>
            /^(src|test|tests|playground|\.github)\//.test(file.path),
        )
    )
        throw new Error('Package contains private source/test files')
    return pack
}
