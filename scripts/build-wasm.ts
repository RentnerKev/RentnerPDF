import { execFileSync } from 'node:child_process'
import { appendFileSync, copyFileSync, readFileSync, rmSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    cargoMessages,
    collectCargoInputs,
    wasmTarget,
    writeCargoInputs,
} from './engine-inputs.ts'

// Builds the WebAssembly engine (core/crates/rentnerpdf-wasm) and its
// wasm-bindgen glue for `--target web`, the one output that loads in
// Node.js, Bun, browsers and Cloudflare Workers. The output goes to
// web/src/wasm/pkg (git-ignored), where the WASM backend's loader finds it
// during development and tests; the generated declarations are committed as
// web/src/wasm/binding.generated.d.ts. Release packaging runs this script in
// .github/workflows/platforms.yml.
//
// A release build uses the `wasm-release` Cargo profile (core/Cargo.toml:
// fat LTO, one codegen unit) and drops the name and producers sections, so
// panic traces show no function names. `--debug` builds the unoptimized dev
// profile and keeps the names. binaryen's wasm-opt is not used: it shrank
// the raw module by 6–8 % but made it larger after gzip and brotli and the
// renders up to 8 % slower (04 – Architecture, "Size, Phase 4").
//
// The wasm-bindgen CLI (on PATH, or the WASM_BINDGEN environment variable)
// must match the wasm-bindgen crate in core/Cargo.lock:
//   cargo install wasm-bindgen-cli --version <version> --locked

const root = fileURLToPath(new URL('../', import.meta.url))
const core = resolve(root, 'core')
const debug = process.argv.includes('--debug')

const lockedVersion = (): string => {
    const lock = readFileSync(resolve(root, 'core/Cargo.lock'), 'utf8')
    const match =
        /\[\[package\]\]\nname = "wasm-bindgen"\nversion = "([^"]+)"/.exec(lock)
    if (!match?.[1]) throw new Error('wasm-bindgen is missing from Cargo.lock')
    return match[1]
}

const version = lockedVersion()
const wasmBindgen = process.env.WASM_BINDGEN ?? 'wasm-bindgen'
let installed: string
try {
    installed = execFileSync(wasmBindgen, ['--version'], {
        encoding: 'utf8',
    }).trim()
} catch (error) {
    throw new Error(
        `wasm-bindgen ${version} is not installed. Run: cargo install wasm-bindgen-cli --version ${version} --locked`,
        { cause: error },
    )
}
if (installed !== `wasm-bindgen ${version}`) {
    throw new Error(
        `${installed} does not match the wasm-bindgen crate ${version}. Run: cargo install wasm-bindgen-cli --version ${version} --locked`,
    )
}

const messages = execFileSync(
    'cargo',
    [
        'build',
        '--locked',
        ...(debug ? [] : ['--profile', 'wasm-release']),
        '-p',
        'rentnerpdf-wasm',
        '--target',
        wasmTarget,
        cargoMessages,
    ],
    { cwd: core, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] },
)
const inputs = collectCargoInputs(core, messages, 'rentnerpdf_wasm')

const output = resolve(root, 'web/src/wasm/pkg')
rmSync(output, { recursive: true, force: true })
execFileSync(
    wasmBindgen,
    [
        '--target',
        'web',
        // `__wbg_reset_state()` instantiates the compiled module again: the
        // WASM backend calls it after a trap (07 – Security).
        '--experimental-reset-state-function',
        ...(debug
            ? []
            : ['--remove-name-section', '--remove-producers-section']),
        '--out-dir',
        output,
        inputs.binary,
    ],
    { stdio: 'inherit' },
)
// Every runtime already loads this file with the module. Keeping the adapter
// here also keeps it out of the browser and worker entry bundles.
const values = readFileSync(resolve(root, 'web/src/wasm/values.ts'), 'utf8')
const adapter = new Bun.Transpiler({ loader: 'ts', target: 'browser' })
appendFileSync(
    resolve(output, 'rentnerpdf_wasm.js'),
    `\n${adapter.transformSync(values)}`,
)
copyFileSync(
    resolve(output, 'rentnerpdf_wasm.d.ts'),
    resolve(root, 'web/src/wasm/binding.generated.d.ts'),
)
writeCargoInputs(
    core,
    output,
    inputs,
    resolve(output, 'rentnerpdf_wasm_bg.wasm'),
)
