import { basename } from 'node:path'
import {
    binaryFileName,
    nativePackageName,
    nativeTargets,
    npmPackageName,
    validRootManifest,
} from '../../../scripts/package-targets.ts'
import type {
    NativeTarget,
    RootManifest,
} from '../../../scripts/Types/package-targets.types.ts'
import { isRecord } from '../lib/runtime.ts'
import type {
    NpmPackOutput,
    PackageIdentity,
    PackedArtifact,
} from './Types/release.types.ts'

export const maxTarballBytes = 64 * 1024 * 1024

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
