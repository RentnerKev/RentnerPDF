import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import {
    basename,
    dirname,
    isAbsolute,
    join,
    relative,
    resolve,
    sep,
} from 'node:path'

export const wasmTarget = 'wasm32-unknown-unknown'
export const browserBinary = 'rentnerpdf_browser.wasm'
export const viewerBinary = 'rentnerpdf_viewer.wasm'
export const layoutBinary = 'rentnerpdf_viewer_layout.wasm'
export const imagesBinary = 'rentnerpdf_viewer_images.wasm'
export const securityBinary = 'rentnerpdf_viewer_security.wasm'
export const writerBinary = 'rentnerpdf_viewer_writer.wasm'
export const invoiceBinary = 'rentnerpdf_invoice.wasm'
export const browserTarget = `${wasmTarget}-browser`
export const viewerTarget = `${wasmTarget}-viewer`
export const layoutTarget = `${wasmTarget}-viewer-layout`
export const imagesTarget = `${wasmTarget}-viewer-images`
export const securityTarget = `${wasmTarget}-viewer-security`
export const writerTarget = `${wasmTarget}-viewer-writer`
export const invoiceTarget = `${wasmTarget}-invoice`
/** The builds with the `viewer` feature. */
export const viewerTargets: readonly string[] = [
    viewerTarget,
    layoutTarget,
    imagesTarget,
    securityTarget,
    writerTarget,
]
export const cargoMessages = '--message-format=json-render-diagnostics'

// All builds share the Cargo target. Each binary has its own receipt.
export function engineTarget(target: string, binary: string): string {
    if (target !== wasmTarget) return target
    switch (basename(binary)) {
        case browserBinary:
            return browserTarget
        case viewerBinary:
            return viewerTarget
        case layoutBinary:
            return layoutTarget
        case imagesBinary:
            return imagesTarget
        case securityBinary:
            return securityTarget
        case writerBinary:
            return writerTarget
        case invoiceBinary:
            return invoiceTarget
        default:
            return target
    }
}

export function engineInputsFile(target: string, binary: string): string {
    return `${engineTarget(target, binary)}.cargo-inputs.json`
}

/**
 * The rustc flag that keeps the toolchain's path out of the engines. With the
 * `rust-src` component, rustc names the standard library's sources by their
 * local path; without it, by the virtual path that this flag restores.
 */
export function remapStandardLibrary(core: string): string {
    function rustc(...args: string[]): string {
        return execFileSync('rustc', args, {
            cwd: core,
            encoding: 'utf8',
        }).trim()
    }
    const commit = /^commit-hash: ([0-9a-f]{40})$/m.exec(rustc('-vV'))?.[1]
    if (!commit) throw new Error('Missing the commit hash of rustc')
    const sources = join(rustc('--print', 'sysroot'), 'lib/rustlib/src/rust')
    return `--remap-path-prefix=${sources}=/rustc/${commit}`
}

const libraryKinds = new Set(['lib', 'rlib', 'staticlib', 'dylib', 'cdylib'])

interface CompilerArtifact {
    reason: 'compiler-artifact'
    package_id: string
    manifest_path: string
    target: { name: string; kind: string[] }
    filenames: string[]
    features: string[]
}

export interface CargoEngineInputs {
    target: string
    profile: string
    crates: [id: string, features: string[]][]
}

export function sha256(file: string): string {
    return createHash('sha256').update(readFileSync(file)).digest('hex')
}

function portablePackageId(core: string, id: string, manifest: string): string {
    return id.startsWith('path+')
        ? `path:${relative(core, manifest).split(sep).join('/')}`
        : id
}

export function collectCargoInputs(
    core: string,
    messages: string,
): CargoEngineInputs & { binary: string } {
    const artifacts: CompilerArtifact[] = []
    let engine: CompilerArtifact | undefined
    for (const line of messages.split(/\r?\n/)) {
        if (!line.startsWith('{')) continue
        const message = JSON.parse(line) as { reason: string }
        if (message.reason !== 'compiler-artifact') continue
        const artifact = message as CompilerArtifact
        artifacts.push(artifact)
        if (
            engine === undefined &&
            artifact.target.name === 'rentnerpdf' &&
            artifact.target.kind.includes('cdylib')
        ) {
            engine = artifact
        }
    }
    const binary = engine?.filenames.find((file) =>
        /\.(?:dll|so|dylib|wasm)$/.test(file),
    )
    if (!engine || !binary)
        throw new Error('Missing Cargo cdylib output for rentnerpdf')

    // Both builds pass --target, even for the host triple. Cargo puts target
    // libraries below <target>/<profile> and host tools below <profile>:
    // in deps/ before Cargo 1.100, in build/<crate>/<hash>/out/ since.
    const directory = dirname(resolve(binary))
    const target = basename(dirname(directory))
    const profileDirectory = basename(directory)
    const profile = profileDirectory === 'debug' ? 'dev' : profileDirectory
    function inTargetProfile(file: string): boolean {
        const path = relative(directory, resolve(file))
        return path !== '' && !path.startsWith('..') && !isAbsolute(path)
    }
    const crates = new Map<string, string[]>()
    for (const artifact of artifacts) {
        if (
            artifact !== engine &&
            (!artifact.target.kind.some((kind) => libraryKinds.has(kind)) ||
                !artifact.filenames.some(inTargetProfile))
        )
            continue
        const id = portablePackageId(
            core,
            artifact.package_id,
            artifact.manifest_path,
        )
        const existing = crates.get(id)
        const features = existing
            ? [...new Set([...existing, ...artifact.features])].toSorted()
            : [...new Set(artifact.features)].toSorted()
        crates.set(id, features)
    }
    return {
        binary,
        target,
        profile,
        crates: [...crates.entries()].toSorted(([a], [b]) =>
            a < b ? -1 : a > b ? 1 : 0,
        ),
    }
}

export function writeCargoInputs(
    core: string,
    directory: string,
    inputs: CargoEngineInputs,
    binary: string,
    lockSha256: string = sha256(join(core, 'Cargo.lock')),
): void {
    const { target, profile, crates } = inputs
    const receipt = {
        target,
        profile,
        lockSha256,
        binarySha256: sha256(binary),
        crates,
    }
    writeFileSync(
        join(directory, engineInputsFile(target, binary)),
        `${JSON.stringify(receipt, null, 2)}\n`,
    )
}
