import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, rmSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    cargoMessages,
    collectCargoInputs,
    wasmTarget,
    writeCargoInputs,
} from './engine-inputs.ts'

const root = fileURLToPath(new URL('../', import.meta.url))
const core = resolve(root, 'core')
const debug = process.argv.includes('--debug')

const messages = execFileSync(
    'cargo',
    [
        'rustc',
        '--locked',
        ...(debug ? [] : ['--profile', 'wasm-release']),
        '-p',
        'rentnerpdf',
        '--lib',
        '--crate-type',
        'cdylib',
        '--target',
        wasmTarget,
        cargoMessages,
        '--',
        '--cfg',
        'rentnerpdf_wasm',
    ],
    { cwd: core, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] },
)
const inputs = collectCargoInputs(core, messages)

// Bundle the facade and its value adapter into the ESM loaded by every runtime.
const result = await Bun.build({
    entrypoints: [resolve(root, 'web/src/wasm/abi.ts')],
    target: 'browser',
    format: 'esm',
})
const [bundle] = result.outputs
if (
    !result.success ||
    result.outputs.length !== 1 ||
    bundle?.kind !== 'entry-point'
) {
    throw new Error('Expected one WebAssembly facade bundle', {
        cause: result.logs,
    })
}

const output = resolve(root, 'web/src/wasm/pkg')
const binary = resolve(output, 'rentnerpdf_wasm_bg.wasm')
rmSync(output, { recursive: true, force: true })
mkdirSync(output, { recursive: true })
await Bun.write(resolve(output, 'rentnerpdf_wasm.js'), bundle)
copyFileSync(inputs.binary, binary)
writeCargoInputs(core, output, inputs, binary)
