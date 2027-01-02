import {
    browserBinary,
    imagesBinary,
    invoiceBinary,
    layoutBinary,
    securityBinary,
    viewerBinary,
    writerBinary,
} from './engine-inputs.ts'
import { dictionaryFiles } from '../web/src/wasm/dictionaries.ts'
import { isRecord } from './lib/runtime.ts'
import type {
    NativeTarget,
    PackageIndexEntry,
    RootManifest,
} from './Types/package-targets.types.ts'

// The npm packages and the build targets behind them. The builds, the release
// scripts in `.github` and the end-to-end checks share these names.

export const npmPackageName = '@rentnerkev/pdf'

const packageVersion = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/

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

/** The npm package with the native addon of `target`. */
export function nativePackageName(target: NativeTarget): string {
    return `${npmPackageName}-${target.name}`
}

export const releasePackageNames = [
    npmPackageName,
    ...nativeTargets.map(nativePackageName),
]

/** WebAssembly runtime files produced by `bun run build:wasm`. */
export const engineWasmFiles = [
    'rentnerpdf_wasm.js',
    'rentnerpdf_wasm_bg.wasm',
] as const
/** The engine of the workers in a browser, and the dictionaries it loads. */
export const browserWasmFiles = [browserBinary, ...dictionaryFiles] as const
export const viewerWasmFiles = [
    'rentnerpdf_viewer.js',
    viewerBinary,
    layoutBinary,
    imagesBinary,
    securityBinary,
    writerBinary,
] as const
/** The worker of `createWorkerEngine()` without `worker`. */
export const renderWorkerFiles = ['rentnerpdf_worker.js'] as const
/** The invoice module of `readXmlInvoice()` and `validateXmlInvoice()`, loaded on first use. */
export const invoiceWasmFiles = [invoiceBinary] as const
export const wasmFiles = [
    ...engineWasmFiles,
    ...browserWasmFiles,
    ...viewerWasmFiles,
    ...renderWorkerFiles,
    ...invoiceWasmFiles,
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
