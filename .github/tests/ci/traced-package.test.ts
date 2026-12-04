import { expect, test } from 'bun:test'
import {
    checkTracedPackage,
    megabytes,
    packageFiles,
} from '../../scripts/ci/traced-package.ts'

const engineFiles = [
    'dist/fonts/NotoSans-Regular.ttf',
    'dist/wasm/pkg/rentnerpdf_wasm.js',
    'dist/wasm/pkg/rentnerpdf_wasm_bg.wasm',
]

/** A traced package with the engine files and the given native bindings. */
const traced = (
    targets: readonly string[],
    without: readonly string[] = [],
): Map<string, number> =>
    new Map(
        [
            ...engineFiles,
            ...targets.map((target) => `dist/native/rentnerpdf.${target}.node`),
        ]
            .filter((path) => !without.includes(path))
            .map((path) => [path, 1024 * 1024]),
    )

test('finds the package in hoisted, isolated and Windows layouts', () => {
    expect(
        packageFiles([
            {
                path: '/out/node_modules/@rentnerkev/pdf/dist/index.js',
                size: 10,
            },
            {
                path: '/out/node_modules/.bun/@rentnerkev+pdf@1.1.0/node_modules/@rentnerkev/pdf/dist/native/rentnerpdf.linux-x64-gnu.node',
                size: 20,
            },
            {
                path: String.raw`C:\out\node_modules\@rentnerkev\pdf\dist\fonts\NotoSans-Regular.ttf`,
                size: 30,
            },
            { path: '/out/node_modules/react/index.js', size: 40 },
        ]),
    ).toEqual(
        new Map([
            ['dist/index.js', 10],
            ['dist/native/rentnerpdf.linux-x64-gnu.node', 20],
            ['dist/fonts/NotoSans-Regular.ttf', 30],
        ]),
    )
})

test('accepts all bindings, or only the one a pruned output keeps', () => {
    expect(
        checkTracedPackage(
            traced(['win32-x64-msvc', 'linux-x64-gnu']),
            'linux-x64-gnu',
        ),
    ).toEqual({
        targets: ['linux-x64-gnu', 'win32-x64-msvc'],
        bytes: 5 * 1024 * 1024,
    })
    expect(
        checkTracedPackage(
            traced(['linux-x64-gnu']),
            'linux-x64-gnu',
            'linux-x64-gnu',
        ).targets,
    ).toEqual(['linux-x64-gnu'])
})

test('rejects a missing WebAssembly fallback, host binding or extra binding', () => {
    expect(() =>
        checkTracedPackage(
            traced(
                ['linux-x64-gnu'],
                ['dist/wasm/pkg/rentnerpdf_wasm_bg.wasm'],
            ),
            'linux-x64-gnu',
        ),
    ).toThrow(
        'The server output lacks @rentnerkev/pdf/dist/wasm/pkg/rentnerpdf_wasm_bg.wasm',
    )
    expect(() =>
        checkTracedPackage(traced(['win32-x64-msvc']), 'linux-x64-gnu'),
    ).toThrow('lacks @rentnerkev/pdf/dist/native/rentnerpdf.linux-x64-gnu.node')
    expect(() =>
        checkTracedPackage(
            traced(['linux-x64-gnu', 'linux-arm64-gnu']),
            'linux-x64-gnu',
            'linux-x64-gnu',
        ),
    ).toThrow(
        'has the native bindings linux-arm64-gnu, linux-x64-gnu; expected only linux-x64-gnu',
    )
})

test('formats sizes in megabytes', () => {
    expect(megabytes(17.25 * 1024 * 1024)).toBe('17.3 MB')
})
