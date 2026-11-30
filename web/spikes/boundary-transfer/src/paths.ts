import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

/** Repository root, resolved from `web/spikes/boundary-transfer/src`. */
export const repoRoot = fileURLToPath(new URL('../../../../', import.meta.url))

/** Standalone Cargo workspace of the spike. */
export const cargoWorkspace = join(repoRoot, 'core/spikes/boundary-transfer')

/** Cargo target directory (see the workspace's `.cargo/config.toml`). */
export const targetDir = join(repoRoot, 'core/target/spikes/boundary-transfer')

export const nativeAddon = join(targetDir, 'release/transfer_napi.node')

export const wasmBindgenDir = join(targetDir, 'wasm-bindgen')

/** wasm-bindgen output of the size-optimized single-decoder builds. */
export const wasmSizeDir = join(targetDir, 'wasm-size')

export const spikeRoot = fileURLToPath(new URL('../', import.meta.url))

export const resultsDir = join(spikeRoot, 'results')

export const fixturesDir = join(
    cargoWorkspace,
    'crates/transfer-ir/tests/fixtures',
)
