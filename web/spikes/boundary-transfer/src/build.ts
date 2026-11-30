import { spawnSync } from 'node:child_process'
import { copyFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'

import {
    cargoWorkspace,
    nativeAddon,
    targetDir,
    wasmBindgenDir,
    wasmSizeDir,
} from './paths.ts'

/**
 * Builds the spike binaries into core/target/spikes/boundary-transfer:
 * the napi-rs addon, the wasm-bindgen module, and size-optimized WASM
 * builds with one decoder each (code-size measurement).
 *
 * wasm-bindgen 0.2.130 must be on PATH or given via WASM_BINDGEN.
 */

const wasmBindgen = process.env.WASM_BINDGEN ?? 'wasm-bindgen'
const wasmTarget = 'wasm32-unknown-unknown'

function run(command: string, args: string[], cwd = cargoWorkspace): void {
    console.log(`$ ${command} ${args.join(' ')}`)
    const result = spawnSync(command, args, { cwd, stdio: 'inherit' })
    if (result.status !== 0) {
        throw new Error(`${command} failed with status ${result.status}`)
    }
}

function nativeLibraryName(): string {
    if (process.platform === 'win32') return 'transfer_napi.dll'
    if (process.platform === 'darwin') return 'libtransfer_napi.dylib'
    return 'libtransfer_napi.so'
}

run('cargo', ['build', '--locked', '--release', '-p', 'transfer-napi'])
copyFileSync(join(targetDir, 'release', nativeLibraryName()), nativeAddon)

run('cargo', [
    'build',
    '--locked',
    '--release',
    '-p',
    'transfer-wasm',
    '--target',
    wasmTarget,
])
run(wasmBindgen, [
    '--target',
    'web',
    '--out-dir',
    wasmBindgenDir,
    join(targetDir, wasmTarget, 'release/transfer_wasm.wasm'),
])

const sizeVariants = ['baseline', 'json', 'columnar', 'binary', 'msgpack']
for (const variant of sizeVariants) {
    const features = variant === 'baseline' ? [] : ['--features', variant]
    run('cargo', [
        'build',
        '--locked',
        '--profile',
        'size',
        '-p',
        'transfer-wasm',
        '--target',
        wasmTarget,
        '--no-default-features',
        ...features,
    ])
    const outDir = join(wasmSizeDir, variant)
    mkdirSync(outDir, { recursive: true })
    // No wasm-opt here: sizes are relative between decoders, not final.
    run(wasmBindgen, [
        '--target',
        'web',
        '--remove-name-section',
        '--remove-producers-section',
        '--out-dir',
        outDir,
        join(targetDir, wasmTarget, 'size/transfer_wasm.wasm'),
    ])
}
