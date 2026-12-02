import { isRecord } from '../lib/runtime.ts'
import { basename } from 'node:path'
import type { PackageIdentity, PackedArtifact } from './Types/release.types.ts'
import type {
    NativeTarget,
    PackageIndexEntry,
    RootManifest,
} from './Types/packages.types.ts'

const nativeTargets: readonly NativeTarget[] = [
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

const wasmFiles = [
    'rentnerpdf_wasm.js',
    'rentnerpdf_wasm.d.ts',
    'rentnerpdf_wasm_bg.wasm',
    'rentnerpdf_wasm_bg.wasm.d.ts',
] as const

/**
 * License files every package ships: the project license and the notices for
 * third-party material compiled into the engine (Tailwind's default theme).
 */
export const legalFiles = ['LICENSE', 'THIRD_PARTY_NOTICES.md'] as const

/** Files the WebAssembly package ships, as produced by `wasm-bindgen --target web`. */
export function wasmPackageFiles(): readonly string[] {
    return wasmFiles
}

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

export function releasePackageNames(): string[] {
    return [
        ...nativeTargets.map(({ name }) => `@rentnerkev/pdf-${name}`),
        '@rentnerkev/pdf-wasm',
        '@rentnerkev/pdf',
    ]
}

/** napi-rs platform name of the running host (glibc assumed on Linux). */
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
    return `${root.napi.binaryName}.${target.name}.node`
}

export function validRootManifest(value: unknown): value is RootManifest {
    if (!isRecord(value) || !isRecord(value.napi)) return false
    const { napi } = value
    return (
        value.name === '@rentnerkev/pdf' &&
        typeof value.version === 'string' &&
        /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(value.version) &&
        typeof value.description === 'string' &&
        value.license === 'MIT' &&
        isRecord(value.repository) &&
        typeof value.homepage === 'string' &&
        isRecord(value.bugs) &&
        isRecord(value.publishConfig) &&
        napi.binaryName === 'rentnerpdf' &&
        napi.packageName === value.name &&
        Array.isArray(napi.targets) &&
        napi.targets.length > 0 &&
        napi.targets.every(
            (triple) =>
                typeof triple === 'string' &&
                nativeTargets.some((entry) => entry.triple === triple),
        )
    )
}

function sharedFields(root: RootManifest): Record<string, unknown> {
    return {
        version: root.version,
        license: root.license,
        repository: root.repository,
        homepage: root.homepage,
        bugs: root.bugs,
        publishConfig: root.publishConfig,
    }
}

export function platformManifest(
    root: RootManifest,
    target: NativeTarget,
): Record<string, unknown> {
    const binary = binaryFileName(root, target)
    return {
        name: `${root.napi.packageName}-${target.name}`,
        description: `Native ${target.name} binary for ${root.name}. Install ${root.name} instead of this package.`,
        ...sharedFields(root),
        os: [target.os],
        cpu: [target.cpu],
        ...(target.libc ? { libc: [target.libc] } : {}),
        main: binary,
        files: [binary, ...legalFiles],
        ...(root.engines?.node ? { engines: { node: root.engines.node } } : {}),
    }
}

/**
 * Publishable main manifest: development-only fields are removed, the
 * staged platform packages become exact-version optional dependencies and
 * the WebAssembly package an exact-version optional peer, so pnpm and Yarn
 * let the main package import it where the consumer installs it. The root
 * manifest's own optional peers (`react`, `react-dom` for
 * `@rentnerkev/pdf/react`) stay.
 */
export function mainManifest(
    raw: Record<string, unknown>,
    root: RootManifest,
    targets: readonly NativeTarget[],
): Record<string, unknown> {
    const {
        private: _private,
        scripts: _scripts,
        devDependencies: _devDependencies,
        napi: _napi,
        packageManager: _packageManager,
        peerDependencies,
        peerDependenciesMeta,
        ...published
    } = raw
    const wasm = `${root.napi.packageName}-wasm`
    return {
        ...published,
        optionalDependencies: Object.fromEntries(
            targets.map((target) => [
                `${root.napi.packageName}-${target.name}`,
                root.version,
            ]),
        ),
        peerDependencies: {
            ...(isRecord(peerDependencies) ? peerDependencies : {}),
            [wasm]: root.version,
        },
        peerDependenciesMeta: {
            ...(isRecord(peerDependenciesMeta) ? peerDependenciesMeta : {}),
            [wasm]: { optional: true },
        },
    }
}

export function wasmManifest(root: RootManifest): Record<string, unknown> {
    return {
        name: `${root.napi.packageName}-wasm`,
        description: `WebAssembly build of ${root.name} for browsers and edge runtimes.`,
        ...sharedFields(root),
        type: 'module',
        main: './rentnerpdf_wasm.js',
        types: './rentnerpdf_wasm.d.ts',
        exports: {
            '.': {
                types: './rentnerpdf_wasm.d.ts',
                import: './rentnerpdf_wasm.js',
            },
            './rentnerpdf_wasm_bg.wasm': './rentnerpdf_wasm_bg.wasm',
            './package.json': './package.json',
        },
        files: [...wasmFiles, ...legalFiles],
        sideEffects: false,
    }
}

export function releasePackageManifests(raw: Record<string, unknown>) {
    if (
        !validRootManifest(raw) ||
        raw.private !== true ||
        raw.publishConfig.access !== 'public' ||
        raw.publishConfig.registry !== 'https://registry.npmjs.org' ||
        new Set(raw.napi.targets).size !== nativeTargets.length ||
        raw.napi.targets.length !== nativeTargets.length
    )
        throw new Error(
            'Expected the private source manifest and all native targets',
        )
    return [
        ...nativeTargets.map((target) => platformManifest(raw, target)),
        wasmManifest(raw),
        mainManifest(raw, raw, raw.napi.targets.map(nativeTarget)),
    ]
}

export function validPackageIndex(
    value: unknown,
): value is PackageIndexEntry[] {
    return (
        Array.isArray(value) &&
        value.length > 0 &&
        value.every(
            (entry) =>
                isRecord(entry) &&
                typeof entry.name === 'string' &&
                /^@rentnerkev\/pdf(?:-[a-z0-9-]+)?$/.test(entry.name) &&
                typeof entry.version === 'string' &&
                typeof entry.file === 'string' &&
                /^[\w.@-]+\.tgz$/.test(entry.file) &&
                isRecord(entry.manifest) &&
                entry.manifest.name === entry.name &&
                entry.manifest.version === entry.version,
        )
    )
}

export function checkedPackedArtifact(
    packs: PackedArtifact[],
    expected: PackageIdentity,
): PackedArtifact {
    if (
        packs.length !== 1 ||
        packs[0].name !== expected.name ||
        packs[0].version !== expected.version ||
        basename(packs[0].filename) !== packs[0].filename ||
        !packs[0].filename.endsWith('.tgz')
    )
        throw new Error('Invalid packed artifact')
    if (
        packs[0].files.some((file) =>
            /^(src|test|tests|playground|\.github)\//.test(file.path),
        )
    )
        throw new Error('Package contains private source/test files')
    return packs[0]
}
