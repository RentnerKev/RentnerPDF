import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, readFileSync, rmSync } from 'node:fs'
import { resolve } from 'node:path'
import manifest from '../../package.json' with { type: 'json' }
import { cargoMessages } from '../engine-inputs.ts'
import {
    binaryFileName,
    hostTargetName,
    nativeTargetByName,
} from '../package-targets.ts'
import { readLcov, type Coverage } from './lcov.ts'
import { rustTestCode } from './rust-tests.ts'
import { repositoryPath, root, rustSources } from './sources.ts'
import { run } from './run.ts'
import { runTestProcesses } from './test-processes.ts'
import { measureTypeScript } from './typescript.ts'

const core = resolve(root, 'core')
const features = ['--locked', '--features', 'letterhead-redraw,viewer']
const library = { win32: 'rentnerpdf.dll', darwin: 'librentnerpdf.dylib' }

/** The variable with the pattern of the files that get the counters. */
const profile = 'LLVM_PROFILE_FILE'
/** In such a pattern: write the counters while the program runs. */
const continuous = '%c'

/** A Cargo build with counters. */
interface Instrumented {
    readonly target: string
    readonly env: Readonly<Record<string, string>>
    /** The pattern for programs that must write their counters all the time. */
    readonly continuousPattern: string
}

/** Removes earlier counters and returns how to build and test with new ones. */
function instrument(): Instrumented {
    const target = resolve(core, 'target/llvm-cov-target')
    const build = {
        CARGO_TARGET_DIR: target,
        // Counters slow down debug builds beyond the time limits of some
        // tests. Optimized code keeps the same counters and debug checks.
        CARGO_PROFILE_DEV_OPT_LEVEL: '1',
        // The report takes the lines from the counters, not from here.
        CARGO_PROFILE_DEV_DEBUG: 'none',
    }
    const output = execFileSync(
        'cargo',
        ['llvm-cov', 'show-env', '--continuous-mode'],
        {
            cwd: core,
            env: { ...process.env, ...build },
            encoding: 'utf8',
            stdio: ['ignore', 'pipe', 'inherit'],
        },
    )
    const variables = output.matchAll(/^(\w+)=(?:'(.*)'|(.*))$/gm)
    const { [profile]: continuousPattern = '', ...env } = Object.fromEntries(
        Array.from(variables, ([, name, quoted, plain]) => [
            name,
            quoted ?? plain ?? '',
        ]),
    )
    if (!continuousPattern.includes(continuous))
        throw new Error('cargo llvm-cov has no continuous mode')
    const instrumented = {
        target,
        env: {
            ...env,
            ...build,
            [profile]: continuousPattern.replace(continuous, ''),
        },
        continuousPattern,
    }
    run('cargo', ['llvm-cov', 'clean', '--workspace'], {
        cwd: core,
        env: instrumented.env,
    })
    return instrumented
}

/** The lines of `core/src` without test code, from the counters so far. */
function readCounters(
    { env }: Instrumented,
    directory: string,
    name: string,
): Coverage {
    const report = resolve(directory, name)
    run('cargo', ['llvm-cov', 'report', '--lcov', '--output-path', report], {
        cwd: core,
        env,
    })
    const testCode = rustTestCode(
        new Map(
            rustSources().map((file) => [
                file,
                readFileSync(resolve(root, file), 'utf8'),
            ]),
        ),
    )
    const coverage = readLcov(readFileSync(report, 'utf8'), (reported) => {
        const file = repositoryPath(reported)
        const tests = testCode.get(file)
        return tests === undefined || tests === 'all' ? undefined : file
    })
    for (const [file, lines] of coverage) {
        const tests = testCode.get(file)
        if (tests === undefined || tests === 'all') continue
        for (const line of tests) lines.delete(line)
    }
    return coverage
}

/** Builds the test programs of the crate and returns their paths. */
function testPrograms(env: Readonly<Record<string, string>>): string[] {
    const messages = execFileSync(
        'cargo',
        ['test', '--tests', '--no-run', cargoMessages, ...features],
        {
            cwd: core,
            env: { ...process.env, ...env },
            encoding: 'utf8',
            maxBuffer: Infinity,
            stdio: ['ignore', 'pipe', 'inherit'],
        },
    )
    return messages
        .split('\n')
        .filter((line) => line.startsWith('{'))
        .map((line) => JSON.parse(line) as CargoMessage)
        .filter(({ profile: built }) => built?.test === true)
        .map(({ executable }) => executable)
        .filter((path) => typeof path === 'string')
}

/** What a test program's message says; other messages lack these fields. */
interface CargoMessage {
    readonly profile?: { readonly test: boolean }
    readonly executable?: string | null
}

/** Runs the Rust tests with the features of CI under cargo-llvm-cov. */
export async function measureRustTests(directory: string): Promise<Coverage> {
    const instrumented = instrument()
    const { env } = instrumented
    await runTestProcesses(testPrograms(env), { cwd: core, env })
    return readCounters(instrumented, directory, 'llvm-rust-tests.info')
}

/** Builds the Node-API library with counters. */
function buildAddon({ env, target }: Instrumented, directory: string): string {
    run(
        'cargo',
        [
            'rustc',
            '--lib',
            '--crate-type',
            'cdylib',
            ...features,
            '--',
            '--cfg',
            'rentnerpdf_napi',
            // As in scripts/build-native.ts.
            ...(process.platform === 'linux'
                ? ['-C', 'link-arg=-Wl,-z,nodelete']
                : []),
        ],
        { cwd: core, env },
    )
    const file =
        process.platform === 'win32' || process.platform === 'darwin'
            ? library[process.platform]
            : 'librentnerpdf.so'
    const addon = resolve(directory, 'rentnerpdf.node')
    copyFileSync(resolve(target, 'debug', file), addon)
    return addon
}

/**
 * Runs `measure` with `addon` in the place of the local build, which some
 * tests load. A local build that is there already stays.
 */
function withLocalBuild<T>(addon: string, measure: () => T): T {
    const local = resolve(
        root,
        'web/src/native',
        binaryFileName(manifest, nativeTargetByName(hostTargetName())),
    )
    if (existsSync(local)) return measure()
    copyFileSync(addon, local)
    try {
        return measure()
    } finally {
        rmSync(local)
    }
}

/**
 * Runs the package tests once for both languages: with Bun's line coverage,
 * and on a Node-API library with counters. Needs the WebAssembly and package
 * builds.
 */
export function measurePackageTests(directory: string): {
    readonly rust: Coverage
    readonly typeScript: Coverage
} {
    const instrumented = instrument()
    const addon = buildAddon(instrumented, directory)
    const typeScript = withLocalBuild(addon, () =>
        measureTypeScript(resolve(directory, 'typescript'), {
            ...instrumented.env,
            RENTNERPDF_NATIVE_LIBRARY_PATH: addon,
            // On Linux, Bun leaves without the exit handlers that write the
            // counters. On Windows it runs them, and writing all the time
            // makes tests many times slower.
            ...(process.platform === 'win32'
                ? {}
                : { [profile]: instrumented.continuousPattern }),
        }),
    )
    const rust = readCounters(
        instrumented,
        directory,
        'llvm-package-tests.info',
    )
    const exports = rust.get('core/src/bindings/napi/exports.rs')
    if (!Array.from(exports?.values() ?? []).some((hits) => hits > 0)) {
        throw new Error('The package tests left no counters of the bindings')
    }
    return { rust, typeScript }
}
