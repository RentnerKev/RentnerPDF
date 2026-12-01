import { execFileSync } from 'node:child_process'
import { copyFileSync, readFileSync, rmSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

// Builds the WebAssembly engine (core/crates/rentnerpdf-wasm) and its
// wasm-bindgen glue for `--target web`, the one output that loads in
// Node.js, Bun, browsers and Cloudflare Workers. The output goes to
// web/src/wasm/pkg (git-ignored), where the WASM backend's loader finds it
// during development and tests; the generated declarations are committed as
// web/src/wasm/binding.generated.d.ts. Release packaging builds the same
// files in .github/workflows/platforms.yml. `--debug` skips optimizations.
//
// The wasm-bindgen CLI (on PATH, or the WASM_BINDGEN environment variable)
// must match the wasm-bindgen crate in core/Cargo.lock:
//   cargo install wasm-bindgen-cli --version <version> --locked

const root = fileURLToPath(new URL('../', import.meta.url))
const debug = process.argv.includes('--debug')
const profile = debug ? 'debug' : 'release'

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

execFileSync(
    'cargo',
    [
        'build',
        '--locked',
        ...(debug ? [] : ['--release']),
        '-p',
        'rentnerpdf-wasm',
        '--target',
        'wasm32-unknown-unknown',
    ],
    { cwd: resolve(root, 'core'), stdio: 'inherit' },
)

const output = resolve(root, 'web/src/wasm/pkg')
rmSync(output, { recursive: true, force: true })
execFileSync(
    wasmBindgen,
    [
        '--target',
        'web',
        '--out-dir',
        output,
        resolve(
            root,
            `core/target/wasm32-unknown-unknown/${profile}/rentnerpdf_wasm.wasm`,
        ),
    ],
    { stdio: 'inherit' },
)
copyFileSync(
    resolve(output, 'rentnerpdf_wasm.d.ts'),
    resolve(root, 'web/src/wasm/binding.generated.d.ts'),
)
