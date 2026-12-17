import { mkdirSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { readLcov, type Coverage } from './lcov.ts'
import { rustTestCode } from './rust-tests.ts'
import { repositoryPath, root, rustSources } from './sources.ts'
import { run } from './run.ts'

/**
 * Runs the Rust tests with the features of CI under cargo-llvm-cov and
 * returns the lines of `core/src` without test code.
 */
export function measureRust(directory: string): Coverage {
    mkdirSync(directory, { recursive: true })
    const report = resolve(directory, 'rust.lcov')
    run(
        'cargo',
        [
            'llvm-cov',
            '--locked',
            '--features',
            'letterhead-redraw,viewer',
            '--lcov',
            '--output-path',
            report,
        ],
        {
            cwd: resolve(root, 'core'),
            // Counters slow down debug builds beyond the time limits of some
            // tests. Optimized code keeps the same counters and debug checks.
            env: { CARGO_PROFILE_DEV_OPT_LEVEL: '1' },
        },
    )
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
