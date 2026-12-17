import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { readLcov, type Coverage } from './lcov.ts'
import { rustTestCode } from './rust-tests.ts'
import { repositoryPath, root, rustSources } from './sources.ts'
import { run } from './run.ts'

const core = resolve(root, 'core')
const features = ['--locked', '--features', 'letterhead-redraw,viewer']
const library = { win32: 'rentnerpdf.dll', darwin: 'librentnerpdf.dylib' }

/** The variable with the pattern of the files that get the counters. */
const profile = 'LLVM_PROFILE_FILE'
/** In such a pattern: write the counters while the program runs. */
const continuous = '%c'

/** The environment in which Cargo builds and tests with counters. */
function instrumented(target: string): Record<string, string> {
    const env = {
        CARGO_TARGET_DIR: target,
        // Counters slow down debug builds beyond the time limits of some
        // tests. Optimized code keeps the same counters and debug checks.
        CARGO_PROFILE_DEV_OPT_LEVEL: '1',
    }
    const output = execFileSync(
        'cargo',
        ['llvm-cov', 'show-env', '--continuous-mode'],
        {
            cwd: core,
            env: { ...process.env, ...env },
            encoding: 'utf8',
            stdio: ['ignore', 'pipe', 'inherit'],
        },
    )
    const variables = output.matchAll(/^(\w+)=(?:'(.*)'|(.*))$/gm)
    return Object.assign(
        env,
        Object.fromEntries(
            Array.from(variables, ([, name, quoted, plain]) => [
                name,
                quoted ?? plain,
            ]),
        ),
    )
}

/** Builds the Node-API library with counters and runs the package tests with it. */
function testBindings(
    directory: string,
    target: string,
    env: Readonly<Record<string, string>>,
    pattern: string,
): void {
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
    run(
        process.execPath,
        [
            'test',
            '--tsconfig-override',
            'tsconfig.type-tests.json',
            '--timeout=60000',
        ],
        {
            cwd: root,
            env: {
                ...env,
                RENTNERPDF_NATIVE_LIBRARY_PATH: addon,
                // On Linux, Bun leaves without the exit handlers that write
                // the counters. On Windows it runs them, and writing all the
                // time makes tests many times slower.
                ...(process.platform === 'win32' ? {} : { [profile]: pattern }),
            },
        },
    )
}

/**
 * Runs the Rust tests with the features of CI, and the package tests on the
 * Node-API library, under cargo-llvm-cov. Returns the lines of `core/src`
 * without test code. Needs the WebAssembly and package builds.
 */
export function measureRust(directory: string): Coverage {
    mkdirSync(directory, { recursive: true })
    const report = resolve(directory, 'rust.lcov')
    const target = resolve(core, 'target/llvm-cov-target')
    const { [profile]: pattern = '', ...env } = instrumented(target)
    if (!pattern.includes(continuous))
        throw new Error('cargo llvm-cov has no continuous mode')
    env[profile] = pattern.replace(continuous, '')
    run('cargo', ['llvm-cov', 'clean', '--workspace'], { cwd: core, env })
    run('cargo', ['test', '--tests', ...features], { cwd: core, env })
    testBindings(directory, target, env, pattern)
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
    const exports = coverage.get('core/src/bindings/napi/exports.rs')
    if (!Array.from(exports?.values() ?? []).some((hits) => hits > 0)) {
        throw new Error('The package tests left no counters of the bindings')
    }
    return coverage
}
