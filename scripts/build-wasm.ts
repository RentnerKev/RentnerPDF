import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, rmSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    cargoMessages,
    collectCargoInputs,
    layoutBinary,
    viewerBinary,
    wasmTarget,
    writeCargoInputs,
} from './engine-inputs.ts'

const root = fileURLToPath(new URL('../', import.meta.url))
const core = resolve(root, 'core')
const debug = process.argv.includes('--debug')

function compile(args: string[]) {
    const messages = execFileSync(
        'cargo',
        [
            'rustc',
            '--locked',
            ...(debug ? [] : ['--profile', 'wasm-release']),
            '--lib',
            '--crate-type',
            'cdylib',
            '--target',
            wasmTarget,
            cargoMessages,
            ...args,
        ],
        { cwd: core, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] },
    )
    return collectCargoInputs(core, messages)
}

// Keep each cdylib in its own directory. Cargo uses the same output name.
const engine = compile(['--', '--cfg', 'rentnerpdf_wasm'])
const viewerArgs = [
    '--no-default-features',
    '--features',
    'viewer',
    '--target-dir',
]
// The PDF reader is on the first-page path. Optimize its release binary
// for download and compilation size, keeping normal optimization for layout.
const viewer = compile([
    ...viewerArgs,
    'target/viewer',
    ...(debug ? [] : ['--', '-Copt-level=s']),
])
const layout = compile([
    ...viewerArgs,
    'target/viewer-layout',
    '--',
    '--cfg',
    'rentnerpdf_layout_viewer',
])

async function bundle(entry: string) {
    const result = await Bun.build({
        entrypoints: [resolve(root, 'web/src', entry)],
        target: 'browser',
        format: 'esm',
    })
    const [file] = result.outputs
    if (
        !result.success ||
        result.outputs.length !== 1 ||
        file?.kind !== 'entry-point'
    )
        throw new Error(`Expected one WebAssembly bundle for ${entry}`, {
            cause: result.logs,
        })
    return file
}

const [facade, worker] = await Promise.all([
    bundle('wasm/abi.ts'),
    bundle('viewer/worker.ts'),
])
const output = resolve(root, 'web/src/wasm/pkg')
rmSync(output, { recursive: true, force: true })
mkdirSync(output, { recursive: true })
await Promise.all([
    Bun.write(resolve(output, 'rentnerpdf_wasm.js'), facade),
    Bun.write(resolve(output, 'rentnerpdf_viewer.js'), worker),
])
for (const [file, inputs] of [
    ['rentnerpdf_wasm_bg.wasm', engine],
    [viewerBinary, viewer],
    [layoutBinary, layout],
] as const) {
    const binary = resolve(output, file)
    copyFileSync(inputs.binary, binary)
    writeCargoInputs(core, output, inputs, binary)
}
