import { execFileSync, spawnSync } from 'node:child_process'
import { copyFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    binaryFileName,
    nativeTarget,
    validRootManifest,
} from '../.github/scripts/release/packages.ts'
import manifest from '../package.json' with { type: 'json' }
import {
    cargoMessages,
    collectCargoInputs,
    writeCargoInputs,
} from './engine-inputs.ts'

const root = fileURLToPath(new URL('../', import.meta.url))
const core = resolve(root, 'core')
const args = process.argv.slice(2)
const debug = args[0] === '--debug'
if (debug) args.shift()
const zigIndex = args.indexOf('--zigbuild')
const zig = zigIndex !== -1
if (zig) args.splice(zigIndex, 1)

const separator = args.indexOf('--')
if (separator !== -1) args.splice(separator, 1)
const targetIndex = args.findIndex(
    (arg) => arg === '--target' || arg.startsWith('--target='),
)
const targetArg = args[targetIndex]
let triple: string | undefined
if (targetArg === '--target') {
    triple = args[targetIndex + 1]
    if (!triple || triple.startsWith('-'))
        throw new Error('Missing --target value')
    args.splice(targetIndex, 2)
} else if (targetArg) {
    triple = targetArg.slice('--target='.length)
    args.splice(targetIndex, 1)
}
triple ??= /^host: (\S+)$/m.exec(
    execFileSync('rustc', ['-vV'], { cwd: core, encoding: 'utf8' }),
)?.[1]
if (!triple) throw new Error('Missing Rust target triple')
const target = nativeTarget(triple)
if (!validRootManifest(manifest))
    throw new Error('Unexpected root package.json')
if (zig && target.os !== 'linux')
    throw new Error('--zigbuild requires a Linux target')

const env = { ...process.env }
if (target.libc === 'musl') {
    // Rust otherwise defaults to a static C runtime, which rules out cdylibs.
    if (env.CARGO_ENCODED_RUSTFLAGS !== undefined)
        env.CARGO_ENCODED_RUSTFLAGS = [
            env.CARGO_ENCODED_RUSTFLAGS,
            '-C',
            'target-feature=-crt-static',
        ]
            .filter(Boolean)
            .join('\u001f')
    else
        env.RUSTFLAGS =
            `${env.RUSTFLAGS ?? ''} -C target-feature=-crt-static`.trim()
}

const hasProfile = args.some(
    (arg) =>
        arg === '--release' ||
        arg === '--profile' ||
        arg.startsWith('--profile='),
)
// The Zig driver's rustc subcommand forwards Cargo's cdylib selection.
const build = spawnSync(
    zig ? 'cargo-zigbuild' : (process.env.CARGO ?? 'cargo'),
    [
        'rustc',
        '-p',
        'rentnerpdf',
        '--lib',
        '--crate-type',
        'cdylib',
        '--features',
        'letterhead-redraw',
        '--target',
        zig && target.libc === 'glibc'
            ? `${target.triple}.2.17`
            : target.triple,
        ...(debug || hasProfile ? [] : ['--release']),
        // The former binding package had no features of its own.
        ...args.filter(
            (arg) =>
                arg !== '--all-features' && arg !== '--no-default-features',
        ),
        '--locked',
        cargoMessages,
        '--',
        '--cfg',
        'rentnerpdf_napi',
        // A render can outlive the JavaScript worker that loaded the addon.
        ...(target.os === 'linux' ? ['-C', 'link-arg=-Wl,-z,nodelete'] : []),
    ],
    {
        cwd: core,
        env,
        encoding: 'utf8',
        maxBuffer: 10_000_000,
        stdio: ['ignore', 'pipe', 'inherit'],
    },
)
if (build.error) throw build.error
if (build.signal) throw new Error(`Cargo stopped with ${build.signal}`)
if (build.status !== 0) process.exit(build.status ?? 1)

const inputs = collectCargoInputs(core, build.stdout)
const directory = resolve(root, 'web/src/native')
const binary = resolve(directory, binaryFileName(manifest, target))
copyFileSync(inputs.binary, binary)
writeCargoInputs(core, directory, inputs, inputs.binary)
