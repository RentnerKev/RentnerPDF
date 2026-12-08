import { expect, test } from 'bun:test'
import { join, resolve } from 'node:path'
import { collectCargoInputs } from '../../../scripts/engine-inputs.ts'

test('records the features from target artifacts even when the host builds the same crate', () => {
    const core = resolve('core')
    const target = 'x86_64-pc-windows-msvc'
    const output = join(core, 'target', target, 'release')
    const hostDeps = join(core, 'target', 'release', 'deps')
    const binding = 'rentnerpdf'
    const manifest = join(core, 'crates', 'rentnerpdf', 'Cargo.toml')
    const crate =
        'registry+https://github.com/rust-lang/crates.io-index#example@1.2.3'
    const artifact = {
        reason: 'compiler-artifact',
        package_id: crate,
        manifest_path: 'registry/example/Cargo.toml',
        target: { name: 'example', kind: ['lib'] },
        filenames: [join(output, 'deps', 'libexample.rlib')],
        features: ['zeta', 'alpha'],
    }
    const messages = [
        artifact,
        {
            ...artifact,
            filenames: [join(hostDeps, 'libexample.rlib')],
            features: ['host'],
        },
        {
            ...artifact,
            package_id: `${crate}-macro`,
            target: { name: 'example_derive', kind: ['proc-macro'] },
            filenames: [join(hostDeps, 'example_derive.dll')],
            features: [],
        },
        {
            ...artifact,
            package_id: 'path+file:///build/rentnerpdf#1.0.2',
            manifest_path: manifest,
            target: { name: binding, kind: ['cdylib'] },
            filenames: [join(output, `${binding}.dll`)],
            features: [
                'line-break-dictionaries',
                'letterhead-redraw',
                'default',
            ],
        },
    ]
        .map((value) => JSON.stringify(value))
        .join('\n')

    expect(collectCargoInputs(core, messages)).toEqual({
        binary: join(output, `${binding}.dll`),
        target,
        profile: 'release',
        crates: [
            [
                'path:crates/rentnerpdf/Cargo.toml',
                ['default', 'letterhead-redraw', 'line-break-dictionaries'],
            ],
            [crate, ['alpha', 'zeta']],
        ],
    })
})

test('records target libraries from the build-dir layout of Cargo 1.100', () => {
    const core = resolve('core')
    const target = 'wasm32-unknown-unknown'
    const output = join(core, 'target', target, 'wasm-release')
    const host = join(core, 'target', 'wasm-release', 'build')
    const binding = 'rentnerpdf'
    const crate =
        'registry+https://github.com/rust-lang/crates.io-index#example@1.2.3'
    const library = {
        reason: 'compiler-artifact',
        package_id: crate,
        manifest_path: 'registry/example/Cargo.toml',
        target: { name: 'example', kind: ['lib'] },
        filenames: [
            join(
                output,
                'build',
                'example',
                '0123abcd',
                'out',
                'libexample.rlib',
            ),
        ],
        features: ['std'],
    }
    const messages = [
        library,
        {
            ...library,
            package_id: `${crate}-build`,
            target: { name: 'build_helper', kind: ['lib'] },
            filenames: [
                join(
                    host,
                    'build_helper',
                    '4567cdef',
                    'out',
                    'libbuild_helper.rlib',
                ),
            ],
            features: [],
        },
        {
            ...library,
            package_id: 'path+file:///build/rentnerpdf#1.1.0',
            manifest_path: join(core, 'crates', 'rentnerpdf', 'Cargo.toml'),
            target: { name: binding, kind: ['cdylib'] },
            filenames: [join(output, `${binding}.wasm`)],
            features: ['line-break-dictionaries', 'default'],
        },
    ]
        .map((value) => JSON.stringify(value))
        .join('\n')

    expect(collectCargoInputs(core, messages)).toEqual({
        binary: join(output, `${binding}.wasm`),
        target,
        profile: 'wasm-release',
        crates: [
            [
                'path:crates/rentnerpdf/Cargo.toml',
                ['default', 'line-break-dictionaries'],
            ],
            [crate, ['std']],
        ],
    })
})
