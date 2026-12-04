import { expect, test } from 'bun:test'
import { join, resolve } from 'node:path'
import { collectCargoInputs } from '../../../scripts/engine-inputs.ts'

test('records the features from target artifacts even when the host builds the same crate', () => {
    const core = resolve('core')
    const target = 'x86_64-pc-windows-msvc'
    const output = join(core, 'target', target, 'release')
    const hostDeps = join(core, 'target', 'release', 'deps')
    const binding = 'rentnerpdf_napi'
    const manifest = join(core, 'crates', 'rentnerpdf-napi', 'Cargo.toml')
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
            package_id: 'path+file:///build/rentnerpdf-napi#1.0.2',
            manifest_path: manifest,
            target: { name: binding, kind: ['cdylib'] },
            filenames: [join(output, `${binding}.dll`)],
            features: [],
        },
    ]
        .map((value) => JSON.stringify(value))
        .join('\n')

    expect(collectCargoInputs(core, messages, binding)).toEqual({
        binary: join(output, `${binding}.dll`),
        target,
        profile: 'release',
        crates: [
            ['path:crates/rentnerpdf-napi/Cargo.toml', []],
            [crate, ['alpha', 'zeta']],
        ],
    })
})
