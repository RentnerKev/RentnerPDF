import { execFileSync } from 'node:child_process'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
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
const messages = execFileSync(
    process.execPath,
    [
        'x',
        '--no-install',
        'napi',
        'build',
        '--cwd',
        'core',
        '--platform',
        '--no-js',
        '--manifest-path',
        'crates/rentnerpdf-napi/Cargo.toml',
        '--package-json-path',
        '../package.json',
        '--output-dir',
        '../web/src/native',
        '--dts',
        'binding.generated.d.ts',
        ...(debug ? [] : ['--release']),
        ...args,
        ...(args.includes('--') ? [] : ['--']),
        '--locked',
        cargoMessages,
    ],
    { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] },
)
const inputs = collectCargoInputs(core, messages, 'rentnerpdf_napi')
writeCargoInputs(core, resolve(root, 'web/src/native'), inputs, inputs.binary)
