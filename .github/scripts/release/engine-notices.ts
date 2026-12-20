import { readFileSync, realpathSync } from 'node:fs'
import { isAbsolute, join, relative, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    engineInputsFile,
    sha256,
    engineTarget,
    invoiceTarget,
    layoutTarget,
    viewerTarget,
    wasmTarget,
    type CargoEngineInputs,
} from '../../../scripts/engine-inputs.ts'
import { isRecord, parseJson } from '../lib/runtime.ts'

interface BundledEngine {
    target: string
    binary: string
    inputsDirectory: string
}

interface EngineReceipt extends CargoEngineInputs {
    lockSha256: string
    binarySha256: string
}

const appendixHeading = '## Packaged engines'
const licenseHeading = '### ICC profile license'

function isEngineReceipt(value: unknown): value is EngineReceipt {
    return (
        isRecord(value) &&
        typeof value.target === 'string' &&
        typeof value.profile === 'string' &&
        /^[\w-]+$/.test(value.profile) &&
        typeof value.lockSha256 === 'string' &&
        typeof value.binarySha256 === 'string' &&
        Array.isArray(value.crates) &&
        value.crates.length > 0 &&
        value.crates.every(
            (entry) =>
                Array.isArray(entry) &&
                entry.length === 2 &&
                typeof entry[0] === 'string' &&
                Array.isArray(entry[1]) &&
                entry[1].every((feature) => typeof feature === 'string'),
        )
    )
}

function readEngineInputs(
    { target, binary, inputsDirectory }: BundledEngine,
    lockSha256: string,
    requireRelease: boolean,
): CargoEngineInputs {
    const file = join(inputsDirectory, engineInputsFile(target, binary))
    const receipt = parseJson(readFileSync(file, 'utf8'), isEngineReceipt)
    if (
        receipt.target !== target ||
        receipt.lockSha256 !== lockSha256 ||
        receipt.binarySha256 !== sha256(binary) ||
        (requireRelease && receipt.profile !== engineReleaseProfile(target))
    )
        throw new Error(`Cargo inputs do not match the ${target} engine build`)
    if (
        receipt.crates.length !== 1 ||
        receipt.crates[0]?.[0] !== 'path:Cargo.toml'
    )
        throw new Error(
            `Unexpected Cargo dependencies in the ${target} engine build`,
        )
    if (target === wasmTarget) {
        const variant = engineTarget(target, binary)
        const viewer = variant === viewerTarget || variant === layoutTarget
        if (receipt.crates[0][1].includes('viewer') !== viewer)
            throw new Error(
                'WebAssembly features do not match the packaged binary',
            )
        if (variant !== wasmTarget) return { ...receipt, target: variant }
    }
    return receipt
}

function engineReleaseProfile(target: string): string {
    return target === wasmTarget ||
        target === viewerTarget ||
        target === layoutTarget ||
        target === invoiceTarget
        ? 'wasm-release'
        : 'release'
}

function iccLicense(core: string): string {
    const path = realpathSync(join(core, 'assets/icc/LICENSE'))
    const name = relative(realpathSync(core), path)
    if (isAbsolute(name) || name === '..' || name.startsWith(`..${sep}`))
        throw new Error('ICC license is outside the core directory')
    const text = readFileSync(path, 'utf8').replaceAll('\r\n', '\n').trimEnd()
    if (!text) throw new Error('Empty ICC license')
    return [
        licenseHeading,
        '',
        ...text.split('\n').map((line) => (line ? `    ${line}` : '')),
    ].join('\n')
}

function tableCell(value: string): string {
    return value.replaceAll('|', '\\|').replace(/\r?\n/g, ' ')
}

function buildRow({
    target,
    profile,
}: Pick<CargoEngineInputs, 'target' | 'profile'>): string {
    return `| \`${target}\` | \`${profile}\` |`
}

export function appendEngineNotices(
    manual: string,
    core: string,
    engines: readonly BundledEngine[],
    requireRelease: boolean,
): string {
    const lockSha256 = sha256(join(core, 'Cargo.lock'))
    const builds = engines.map((engine) =>
        readEngineInputs(engine, lockSha256, requireRelease),
    )
    const lines = [
        appendixHeading,
        '',
        'The engines contain only the local RentnerPDF package under the [project license](LICENSE).',
        '',
        '| Cargo target | Cargo profile |',
        '| --- | --- |',
        ...builds.map(buildRow),
        '',
        '| Cargo target | Enabled features |',
        '| --- | --- |',
        ...builds.map(
            ({ target, crates }) =>
                `| \`${target}\` | ${tableCell(crates[0]![1].join(', ') || '—')} |`,
        ),
        '',
        iccLicense(core),
    ]
    return `${manual}${manual.endsWith('\n') ? '\n' : '\n\n'}${lines.join('\n')}\n`
}

export function verifyEngineNotices(
    packed: string,
    manual: string,
    targets: readonly string[],
): void {
    const start = `${manual}${manual.endsWith('\n') ? '\n' : '\n\n'}${appendixHeading}\n`
    if (!packed.startsWith(start))
        throw new Error('Missing manual or generated third-party notices')
    const appendix = packed.slice(start.length)
    const rows = new Set(appendix.split('\n'))
    for (const target of targets)
        if (
            !rows.has(
                buildRow({ target, profile: engineReleaseProfile(target) }),
            )
        )
            throw new Error(
                `Missing packaged third-party notices for ${target}`,
            )
    const engineRows = appendix
        .split('\n')
        .filter((line) => /^\| `[^`]+` \| `[^`]+` \|$/.test(line))
    if (engineRows.length !== targets.length)
        throw new Error(
            'Unexpected packaged engine targets in third-party notices',
        )
    const core = fileURLToPath(new URL('../../../core/', import.meta.url))
    if (!appendix.trimEnd().endsWith(iccLicense(core)))
        throw new Error('Missing or incorrect packaged ICC license')
}
