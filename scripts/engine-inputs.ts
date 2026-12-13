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
export const viewerBinary = 'rentnerpdf_viewer.wasm'
export const layoutBinary = 'rentnerpdf_viewer_layout.wasm'
export const viewerTarget = `${wasmTarget}-viewer`
export const layoutTarget = `${wasmTarget}-viewer-layout`
export const cargoMessages = '--message-format=json-render-diagnostics'

// All three builds share the Cargo target. Each binary has its own receipt.
export function engineTarget(target: string, binary: string): string {
    if (target !== wasmTarget) return target
    switch (basename(binary)) {
        case viewerBinary:
            return viewerTarget
        case layoutBinary:
            return layoutTarget
        default:
            return target
    }
}

export function engineInputsFile(target: string, binary: string): string {
    return `${engineTarget(target, binary)}.cargo-inputs.json`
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
    const artifacts: CompilerArtifact[] = messages
        .split(/\r?\n/)
        .filter((line) => line.startsWith('{'))
        .map((line) => JSON.parse(line) as { reason: string })
        .filter(
            (message): message is CompilerArtifact =>
                message.reason === 'compiler-artifact',
        )
    const engine = artifacts.find(
        ({ target }) =>
            target.name === 'rentnerpdf' && target.kind.includes('cdylib'),
    )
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
    const inTargetProfile = (file: string): boolean => {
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
        const features = [
            ...new Set([...(crates.get(id) ?? []), ...artifact.features]),
        ].toSorted()
        crates.set(id, features)
    }
    return {
        binary,
        target,
        profile,
        crates: [...crates.keys()]
            .toSorted()
            .map((id) => [id, crates.get(id)!]),
    }
}

export function writeCargoInputs(
    core: string,
    directory: string,
    inputs: CargoEngineInputs,
    binary: string,
): void {
    const { target, profile, crates } = inputs
    const receipt = {
        target,
        profile,
        lockSha256: sha256(join(core, 'Cargo.lock')),
        binarySha256: sha256(binary),
        crates,
    }
    writeFileSync(
        join(directory, engineInputsFile(target, binary)),
        `${JSON.stringify(receipt, null, 2)}\n`,
    )
}
