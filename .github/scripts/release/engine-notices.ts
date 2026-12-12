import { execFileSync } from 'node:child_process'
import { readFileSync, readdirSync, realpathSync } from 'node:fs'
import { dirname, isAbsolute, join, relative, resolve, sep } from 'node:path'
import {
    engineInputsSuffix,
    portablePackageId,
    sha256,
    wasmTarget,
    type CargoEngineInputs,
} from '../../../scripts/engine-inputs.ts'
import { isRecord, parseJson } from '../lib/runtime.ts'

interface BundledEngine {
    target: string
    binary: string
    inputsDirectory: string
}

interface CargoPackage {
    id: string
    manifest_path: string
    name: string
    version: string
    source: string | null
    license: string | null
    license_file: string | null
}

interface CargoMetadata {
    packages: CargoPackage[]
    workspace_members: string[]
}

interface EngineReceipt extends CargoEngineInputs {
    lockSha256: string
    binarySha256: string
}

interface AssetLicense {
    file: string
    glyphListHeader?: boolean
}

const appendixHeading = '## Bundled Cargo dependencies'
const cratesIo = 'registry+https://github.com/rust-lang/crates.io-index'
const licenseFilename =
    /^(licen[cs]e|copying|notice|copyright|unlicense|authors)(?:$|[-_.])/i

// Some crates distribute separate license texts for data embedded in their code.
const embeddedAssetLicenses: Readonly<Record<string, AssetLicense>> = {
    rentnerpdf: { file: 'assets/icc/LICENSE' },
    'read-fonts': { file: 'data/glyphlist.txt', glyphListHeader: true },
}

// Published crate archives omit these repository license files. Pin each
// fallback to the source revision recorded in the archive's .cargo_vcs_info.json.
const missingRegistryLicenses: Readonly<
    Record<string, readonly [string, string]>
> = {
    'taffy@0.16.1': ['d0ab9cf7344d702d2d24774d31e5237bde989c14', 'taffy.txt'],
}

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
    const file = join(inputsDirectory, `${target}${engineInputsSuffix}`)
    const receipt = parseJson(readFileSync(file, 'utf8'), isEngineReceipt)
    if (
        receipt.target !== target ||
        receipt.lockSha256 !== lockSha256 ||
        receipt.binarySha256 !== sha256(binary) ||
        (requireRelease && receipt.profile !== engineReleaseProfile(target))
    )
        throw new Error(`Cargo inputs do not match the ${target} engine build`)
    return receipt
}

function engineReleaseProfile(target: string): string {
    return target === wasmTarget ? 'wasm-release' : 'release'
}

function packageLabel(crate: CargoPackage): string {
    return `${crate.name}@${crate.version}`
}

function glyphListLicense(text: string): string {
    // The generated Adobe glyph lookup includes data from this file. Copy its
    // license header before the table description and glyph mappings.
    const headerEnd = text.indexOf('\n# Name:')
    if (headerEnd < 0)
        throw new Error('Missing Adobe Glyph List license header')
    return text.slice(0, headerEnd).replace(/^# ?/gm, '')
}

function relativeLicensePath(root: string, path: string): string {
    const name = relative(root, path)
    if (isAbsolute(name) || name === '..' || name.startsWith(`..${sep}`))
        throw new Error('License file is outside the Cargo source checkout')
    return name.split(sep).join('/')
}

function readSourceLicense(
    directory: string,
    checkout: string | undefined,
    name: string,
): string {
    let path = resolve(directory, name)
    if (checkout) {
        // Git can materialize symlinks as plain files on Windows. The index
        // records their mode and the blob holds the link target on every host.
        const git = (...args: string[]) =>
            execFileSync('git', args, { cwd: checkout, encoding: 'utf8' })
        const seen = new Set<string>()
        while (true) {
            const file = relativeLicensePath(checkout, path)
            const entry = git(
                '--literal-pathspecs',
                'ls-files',
                '--stage',
                '--',
                file,
            )
            const target = /^120000 ([0-9a-f]+) 0\t/.exec(entry)?.[1]
            if (!target) break
            if (seen.has(file))
                throw new Error(`Cyclic license symlink at ${file}`)
            seen.add(file)
            path = resolve(dirname(path), git('cat-file', 'blob', target))
        }
    }
    const real = realpathSync(path)
    relativeLicensePath(checkout ?? directory, real)
    return readFileSync(real, 'utf8')
}

function licenseSource(crate: CargoPackage): {
    directory: string
    checkout: string | undefined
} {
    const directory = realpathSync(dirname(crate.manifest_path))
    const checkout = crate.source?.startsWith('git+')
        ? realpathSync(
              execFileSync('git', ['rev-parse', '--show-toplevel'], {
                  cwd: directory,
                  encoding: 'utf8',
              }).trimEnd(),
          )
        : undefined
    return { directory, checkout }
}

// The license of data a workspace crate embeds, next to its own LICENSE.
export function readAssetLicense(
    crate: CargoPackage,
    assetLicense: AssetLicense,
): [name: string, text: string] {
    const { directory, checkout } = licenseSource(crate)
    const text = readSourceLicense(directory, checkout, assetLicense.file)
    if (!text.trim())
        throw new Error(`Empty license text for ${packageLabel(crate)}`)
    return [
        assetLicense.file,
        assetLicense.glyphListHeader ? glyphListLicense(text) : text,
    ]
}

export function readLicenseFiles(
    crate: CargoPackage,
    assetLicense?: AssetLicense,
): [name: string, text: string][] {
    const { directory, checkout } = licenseSource(crate)
    const readLicense = (file: string) =>
        readSourceLicense(directory, checkout, file)
    const names = new Set(
        readdirSync(directory, { withFileTypes: true })
            .filter(
                (entry) =>
                    (entry.isFile() || entry.isSymbolicLink()) &&
                    licenseFilename.test(entry.name),
            )
            .map((entry) => entry.name),
    )
    if (crate.license_file) {
        const path = relative(directory, resolve(directory, crate.license_file))
        names.add(path.split(sep).join('/'))
    }
    const documents: [string, string][] = [...names]
        .toSorted()
        .map((name) => [name, readLicense(name)])
    const fallback = missingRegistryLicenses[packageLabel(crate)]
    if (documents.length === 0 && crate.source === cratesIo && fallback) {
        const vcs = JSON.parse(
            readFileSync(join(directory, '.cargo_vcs_info.json'), 'utf8'),
        ) as {
            git?: { sha1?: string }
        }
        const [revision, file] = fallback
        if (vcs.git?.sha1 === revision)
            documents.push([
                'LICENSE (upstream)',
                readFileSync(
                    new URL(`./licenses/${file}`, import.meta.url),
                    'utf8',
                ),
            ])
    }
    if (documents.length === 0)
        throw new Error(`Missing license text for ${packageLabel(crate)}`)
    if (assetLicense) {
        const text = readLicense(assetLicense.file)
        documents.push([
            assetLicense.file,
            assetLicense.glyphListHeader ? glyphListLicense(text) : text,
        ])
    }
    if (documents.some(([, text]) => !text.trim()))
        throw new Error(`Empty license text for ${packageLabel(crate)}`)
    return documents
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
    // Metadata supplies license and source fields. The compiler receipts determine
    // which crates and features appear, including separate versions of a crate.
    const metadata = JSON.parse(
        execFileSync(
            'cargo',
            ['metadata', '--locked', '--format-version', '1', '--all-features'],
            {
                cwd: core,
                encoding: 'utf8',
                stdio: ['ignore', 'pipe', 'inherit'],
            },
        ),
    ) as CargoMetadata
    const packages = new Map(
        metadata.packages.map((crate) => [
            portablePackageId(core, crate.id, crate.manifest_path),
            crate,
        ]),
    )
    const workspace = new Set(metadata.workspace_members)
    const texts = new Map<string, number>()
    const licenses = new Map<string, string>()
    const groups = new Map<string, CargoEngineInputs[]>()
    for (const build of builds) {
        const key = JSON.stringify(build.crates)
        const group = groups.get(key)
        if (group) group.push(build)
        else groups.set(key, [build])
    }
    const lines = [
        appendixHeading,
        '',
        'These are the target libraries reported by Cargo for the packaged engines, before link-time optimization.',
        'Identical crate and feature sets share a table. License expressions are taken from the locked Cargo packages.',
        '',
        '### Packaged engine builds',
        '',
        '| Cargo target | Cargo profile |',
        '| --- | --- |',
        ...builds.map(buildRow),
    ]
    for (const [index, group] of [...groups.values()].entries()) {
        lines.push(
            '',
            `### Cargo dependency set ${index + 1}`,
            '',
            group.map(({ target }) => `\`${target}\``).join(', '),
            '',
            '| Crate | Version | Cargo source | Enabled features | Declared license | Upstream texts |',
            '| --- | --- | --- | --- | --- | --- |',
        )
        const crates = group[0]!.crates
            .map(([id, features]) => {
                const crate = packages.get(id)
                if (!crate)
                    throw new Error(
                        `Cargo build input is absent from metadata: ${id}`,
                    )
                return { crate, features }
            })
            .toSorted((left, right) => {
                const a = packageLabel(left.crate)
                const b = packageLabel(right.crate)
                return a < b ? -1 : a > b ? 1 : 0
            })
        for (const { crate, features } of crates) {
            const local = workspace.has(crate.id)
            const assetLicense = embeddedAssetLicenses[crate.name]
            const licenseKey = assetLicense
                ? `${crate.id}\n${assetLicense.file}`
                : crate.id
            let links = licenses.get(licenseKey)
            if (links === undefined) {
                const textLink = ([name, text]: [string, string]) => {
                    const normalized = text.replaceAll('\r\n', '\n').trimEnd()
                    const number = texts.get(normalized) ?? texts.size + 1
                    texts.set(normalized, number)
                    return `[${name}](#cargo-license-text-${number})`
                }
                links = local
                    ? [
                          '[LICENSE](LICENSE)',
                          ...(assetLicense
                              ? [
                                    textLink(
                                        readAssetLicense(
                                            {
                                                ...crate,
                                                manifest_path: join(
                                                    core,
                                                    'Cargo.toml',
                                                ),
                                            },
                                            assetLicense,
                                        ),
                                    ),
                                ]
                              : []),
                      ].join(', ')
                    : readLicenseFiles(crate, assetLicense)
                          .map(textLink)
                          .join(', ')
                licenses.set(licenseKey, links)
            }
            const pathSource = local
                ? 'workspace'
                : portablePackageId(core, crate.id, crate.manifest_path)
            const source =
                crate.source === cratesIo
                    ? 'crates.io'
                    : (crate.source ?? pathSource)
            const cells = [
                crate.name,
                crate.version,
                source,
                features.join(', ') || '—',
                crate.license ?? 'See upstream text',
                links,
            ].map(tableCell)
            lines.push(`| ${cells.join(' | ')} |`)
        }
    }
    for (const [text, number] of texts)
        lines.push(
            '',
            `### Cargo license text ${number}`,
            '',
            ...text.split('\n').map((line) => (line ? `    ${line}` : '')),
        )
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
    if (!rows.has('### Cargo license text 1'))
        throw new Error('Missing packaged Cargo license texts')
}
