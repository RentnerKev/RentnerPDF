import { expect, test } from 'bun:test'
import {
    mkdirSync,
    mkdtempSync,
    rmSync,
    utimesSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    compareDigests,
    comparisonTable,
    directoryDigest,
    isolatedEnvironment,
    parseRepeatableBuildOptions,
} from '../../scripts/ci/repeatable-build.ts'

function all(): boolean {
    return true
}

test('accepts the release targets only', () => {
    expect(
        parseRepeatableBuildOptions([
            '--target',
            'x86_64-unknown-linux-gnu',
            '--zigbuild',
        ]),
    ).toEqual({ target: 'x86_64-unknown-linux-gnu', zigbuild: true })
    expect(
        parseRepeatableBuildOptions(['--target', 'wasm32-unknown-unknown']),
    ).toEqual({ target: 'wasm32-unknown-unknown', zigbuild: false })
    expect(() => parseRepeatableBuildOptions([])).toThrow('--target')
    expect(() =>
        parseRepeatableBuildOptions(['--target', 'x86_64-apple-darwin']),
    ).toThrow('Unsupported native target')
})

test('gives the second build its own caches and no compiler wrapper', () => {
    const env = isolatedEnvironment(
        {
            PATH: '/bin',
            RUSTC_WRAPPER: 'sccache',
            RUSTC_WORKSPACE_WRAPPER: '',
            CARGO_HOME: '/home/me/.cargo',
            CARGO_TARGET_DIR: '/shared/target',
        },
        'caches',
    )
    expect(env.PATH).toBe('/bin')
    expect(env.RUSTC_WRAPPER).toBe('')
    expect(env.CARGO_HOME).toBe(join('caches', 'cargo'))
    expect(env).not.toHaveProperty('CARGO_TARGET_DIR')
    expect(env).not.toHaveProperty('RUSTC_WORKSPACE_WRAPPER')
})

test('hashes a directory by names and contents, not by file times', () => {
    const directory = mkdtempSync(join(tmpdir(), 'repeatable-build-'))
    try {
        function write(name: string, files: Record<string, string>): string {
            const path = join(directory, name)
            mkdirSync(join(path, 'nested'), { recursive: true })
            for (const [file, content] of Object.entries(files))
                writeFileSync(join(path, file), content)
            return path
        }
        const first = write('first', { 'a.js': '1', 'nested/b.js': '2' })
        const second = write('second', { 'nested/b.js': '2', 'a.js': '1' })
        utimesSync(join(second, 'a.js'), 0, 0)
        expect(directoryDigest(first, all)).toBe(directoryDigest(second, all))

        writeFileSync(join(second, 'engine.node'), 'engine')
        expect(directoryDigest(first, all)).not.toBe(
            directoryDigest(second, all),
        )
        expect(directoryDigest(second, (file) => !file.endsWith('.node'))).toBe(
            directoryDigest(first, all),
        )
        expect(() => directoryDigest(first, () => false)).toThrow(
            'No artifacts',
        )
    } finally {
        rmSync(directory, { recursive: true, force: true })
    }
})

test('reports different and missing artifacts', () => {
    const comparisons = compareDigests(
        new Map([
            ['engine.node', 'aa'],
            ['package.tgz', 'bb'],
        ]),
        new Map([
            ['engine.node', 'aa'],
            ['package.tgz', 'cc'],
            ['extra.wasm', 'dd'],
        ]),
    )
    expect(comparisons.map(({ artifact, equal }) => [artifact, equal])).toEqual(
        [
            ['engine.node', true],
            ['package.tgz', false],
            ['extra.wasm', false],
        ],
    )
    const table = comparisonTable('a-target', comparisons)
    expect(table).toContain('| engine.node | aa | aa | equal |')
    expect(table).toContain('| extra.wasm | missing | dd | **different** |')
})
