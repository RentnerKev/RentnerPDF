import { createHash } from 'node:crypto'
import {
    appendFileSync,
    existsSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    readdirSync,
    rmSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, relative, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { sha256, wasmTarget } from '../../../scripts/engine-inputs.ts'
import { flagValue } from '../../../scripts/lib/args.ts'
import { run } from '../../../scripts/lib/process.ts'
import { isMain, parseJson } from '../lib/runtime.ts'
import {
    binaryFileName,
    nativeTarget,
    npmPackageName,
    validPackageIndex,
    validRootManifest,
    wasmFiles,
} from '../../../scripts/package-targets.ts'
import { nativePackageManifest } from '../release/packages.ts'

// Builds the release artifacts of one target twice from the committed HEAD
// and compares their SHA-256 hashes. The first build runs in the caller's
// environment, as a release does. The second has another checkout path, Cargo
// home, target folder and compiler cache, so a path, a time, an order or a
// setting that reaches an artifact shows up as a different hash.

interface RepeatableBuildOptions {
    target: string
    zigbuild: boolean
    work?: string
}

/** SHA-256 hashes by artifact name. */
type Digests = ReadonlyMap<string, string>

interface Comparison {
    artifact: string
    first: string | undefined
    second: string | undefined
    equal: boolean
}

const root = fileURLToPath(new URL('../../../', import.meta.url))

export function parseRepeatableBuildOptions(
    args: readonly string[],
): RepeatableBuildOptions {
    const target = flagValue(args, '--target')
    if (!target) throw new Error('--target <triple> is required')
    if (target !== wasmTarget) nativeTarget(target)
    const work = flagValue(args, '--work')
    return {
        target,
        zigbuild: args.includes('--zigbuild'),
        ...(work ? { work: resolve(work) } : {}),
    }
}

/**
 * The environment of the second build: its own Cargo home and Zig caches, and
 * no compiler wrapper such as a machine-wide sccache. The workspace wrapper
 * must be absent, because Cargo hashes even an empty one into the crate ID.
 */
export function isolatedEnvironment(
    env: NodeJS.ProcessEnv,
    caches: string,
): NodeJS.ProcessEnv {
    const {
        CARGO_TARGET_DIR: _target,
        RUSTC_WORKSPACE_WRAPPER: _wrapper,
        ...inherited
    } = env
    return {
        ...inherited,
        CARGO_HOME: join(caches, 'cargo'),
        RUSTC_WRAPPER: '',
        CARGO_ZIGBUILD_CACHE_DIR: join(caches, 'zigbuild'),
        ZIG_GLOBAL_CACHE_DIR: join(caches, 'zig-global'),
        ZIG_LOCAL_CACHE_DIR: join(caches, 'zig-local'),
    }
}

/**
 * One hash for a directory: file names and contents count, file times and
 * the order of the directory listing do not.
 */
export function directoryDigest(
    directory: string,
    include: (file: string) => boolean,
): string {
    const lines = readdirSync(directory, {
        withFileTypes: true,
        recursive: true,
    })
        .filter((entry) => entry.isFile())
        .map((entry) =>
            relative(directory, join(entry.parentPath, entry.name))
                .split(sep)
                .join('/'),
        )
        .filter(include)
        .toSorted()
        .map((file) => `${sha256(join(directory, file))}  ${file}\n`)
    if (lines.length === 0) throw new Error(`No artifacts in ${directory}`)
    return createHash('sha256').update(lines.join('')).digest('hex')
}

/** The engines have rows of their own. */
function isTypeScriptOutput(file: string): boolean {
    return !file.endsWith('.node') && !file.startsWith('wasm/pkg/')
}

function artifactDigests(checkout: string, target: string): Digests {
    const manifest: unknown = JSON.parse(
        readFileSync(join(checkout, 'package.json'), 'utf8'),
    )
    if (!validRootManifest(manifest))
        throw new Error('Unexpected root package.json')
    const native = target === wasmTarget ? undefined : nativeTarget(target)
    const engines = native
        ? [`web/src/native/${binaryFileName(manifest, native)}`]
        : wasmFiles.map((file) => `web/src/wasm/pkg/${file}`)
    // A native run also packs the main package, but without WebAssembly.
    // Only the tarball that a release would publish is compared.
    const name = native
        ? nativePackageManifest(manifest, native).name
        : npmPackageName
    const tarball = parseJson(
        readFileSync(join(checkout, 'packages/index.json'), 'utf8'),
        validPackageIndex,
    ).find((entry) => entry.name === name)?.file
    if (!tarball) throw new Error(`Missing the ${name} tarball`)
    return new Map([
        ...engines.map(
            (file) =>
                [
                    file.slice(file.lastIndexOf('/') + 1),
                    sha256(join(checkout, file)),
                ] as const,
        ),
        [
            'dist (TypeScript output)',
            directoryDigest(join(checkout, 'dist'), isTypeScriptOutput),
        ] as const,
        [tarball, sha256(join(checkout, 'packages/tarballs', tarball))],
    ])
}

export function compareDigests(first: Digests, second: Digests): Comparison[] {
    return [...new Set([...first.keys(), ...second.keys()])].map((artifact) => {
        const digest = first.get(artifact)
        const other = second.get(artifact)
        return {
            artifact,
            first: digest,
            second: other,
            equal: digest !== undefined && digest === other,
        }
    })
}

export function comparisonTable(
    target: string,
    comparisons: readonly Comparison[],
): string {
    return [
        `### Two builds of ${target}`,
        '',
        '| Artifact | First build (SHA-256) | Second build (SHA-256) | Result |',
        '| --- | --- | --- | --- |',
        ...comparisons.map(
            ({ artifact, first, second, equal }) =>
                `| ${artifact} | ${first ?? 'missing'} | ${second ?? 'missing'} | ${equal ? 'equal' : '**different**'} |`,
        ),
        '',
    ].join('\n')
}

async function build(
    checkout: string,
    env: NodeJS.ProcessEnv,
    { target, zigbuild }: RepeatableBuildOptions,
): Promise<Digests> {
    function bun(args: readonly string[]): Promise<void> {
        return run(process.execPath, args, checkout, env)
    }
    await run(
        'git',
        ['clone', '--quiet', '--no-hardlinks', root, checkout],
        root,
        process.env,
    )
    await bun(['install', '--frozen-lockfile', '--ignore-scripts'])
    await (target === wasmTarget
        ? bun(['run', 'build:wasm'])
        : bun([
              'run',
              'build:native',
              '--target',
              target,
              ...(zigbuild ? ['--zigbuild'] : []),
          ]))
    await bun(['run', 'build:ts'])
    await bun(['run', 'pack:check'])
    return artifactDigests(checkout, target)
}

async function repeatBuild(options: RepeatableBuildOptions): Promise<boolean> {
    const work =
        options.work ?? mkdtempSync(join(tmpdir(), 'rentnerpdf-repeatable-'))
    if (existsSync(work) && readdirSync(work).length > 0)
        throw new Error(`The work directory ${work} is not empty`)
    const first = await build(join(work, 'first'), process.env, options)
    // The second path has another length and another depth.
    const caches = join(work, 'second/caches')
    mkdirSync(caches, { recursive: true })
    const second = await build(
        join(work, 'second/nested/checkout'),
        isolatedEnvironment(process.env, caches),
        options,
    )
    const comparisons = compareDigests(first, second)
    const table = comparisonTable(options.target, comparisons)
    console.log(table)
    if (process.env.GITHUB_STEP_SUMMARY)
        appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${table}\n`)
    const equal = comparisons.every((comparison) => comparison.equal)
    if (equal) rmSync(work, { recursive: true, force: true })
    else console.error(`The two builds differ. Both are kept in ${work}`)
    return equal
}

if (isMain(import.meta.url)) {
    const options = parseRepeatableBuildOptions(process.argv.slice(2))
    if (!(await repeatBuild(options))) process.exitCode = 1
}
