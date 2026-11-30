import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { gzipSync } from 'node:zlib'

import { candidates } from '../encoders/candidates.ts'
import { scenarios } from '../generators/scenarios.ts'
import { nativeAddon, spikeRoot, wasmSizeDir } from '../paths.ts'
import type { CodeSize, PayloadSize } from './Types/bench.types.ts'

/** Payload bytes per scenario and code size of encoders and decoders. */

function measureFile(
    name: string,
    kind: CodeSize['kind'],
    path: string,
): CodeSize {
    const bytes = readFileSync(path)
    return {
        name,
        kind,
        bytes: bytes.byteLength,
        gzip: gzipSync(bytes, { level: 9 }).byteLength,
    }
}

export function payloadSizes(): PayloadSize[] {
    const sizes: PayloadSize[] = []
    for (const scenario of scenarios) {
        const documents = scenario.prepare()()
        for (const candidate of candidates) {
            if (candidate.id === 'object') continue
            let bytes = 0
            for (const document of documents)
                bytes += candidate.bytes(candidate.encode(document))
            sizes.push({
                scenario: scenario.id,
                candidate: candidate.id,
                documents: documents.length,
                bytes,
            })
        }
    }
    return sizes
}

/** Minified bundle of each encoder module (msgpack includes msgpackr). */
export function encoderSizes(): CodeSize[] {
    const outDir = mkdtempSync(join(tmpdir(), 'spike-c-encoders-'))
    try {
        return ['json', 'columnar', 'binary', 'msgpack'].map((name) => {
            const outfile = join(outDir, `${name}.js`)
            const result = spawnSync(
                'bun',
                [
                    'build',
                    join(spikeRoot, `src/encoders/${name}.ts`),
                    '--minify',
                    '--target=node',
                    '--outfile',
                    outfile,
                ],
                { stdio: 'pipe' },
            )
            if (result.status !== 0)
                throw new Error(`bun build failed for ${name}`)
            return measureFile(name, 'js-encoder', outfile)
        })
    } finally {
        rmSync(outDir, { recursive: true, force: true })
    }
}

/** wasm-bindgen output of the size-profile builds with one decoder each. */
export function decoderSizes(): CodeSize[] {
    const sizes = ['baseline', 'json', 'columnar', 'binary', 'msgpack'].map(
        (variant) =>
            measureFile(
                variant,
                'wasm-decoder',
                join(wasmSizeDir, variant, 'transfer_wasm_bg.wasm'),
            ),
    )
    sizes.push({
        name: 'transfer_napi.node (all decoders)',
        kind: 'native-addon',
        bytes: statSync(nativeAddon).size,
        gzip: gzipSync(readFileSync(nativeAddon), { level: 9 }).byteLength,
    })
    return sizes
}
