import { loadNative, loadWasm } from './bindings/load.ts'
import { candidates } from './encoders/candidates.ts'
import { encodeBinary } from './encoders/binary.ts'
import { encodeColumnar } from './encoders/columnar.ts'
import { encodeJson } from './encoders/json.ts'
import { encodeMsgpack } from './encoders/msgpack.ts'
import { scenarios } from './generators/scenarios.ts'

/**
 * Correctness gate: every candidate must decode every scenario into the
 * same Rust IR (compared with `PartialEq` in Rust) and the same checksum,
 * on the native and the WASM binding.
 */

const backends = [loadNative(), await loadWasm()]
let failures = 0

for (const scenario of scenarios) {
    const documents = scenario.prepare()()
    for (const backend of backends) {
        const checksums = new Map<string, number>()
        for (const [index, document] of documents.entries()) {
            const columnar = encodeColumnar(document)
            const mismatch = backend.binding.verify(
                encodeJson(document),
                columnar.json,
                columnar.text,
                columnar.ends,
                columnar.numbers,
                new Uint8Array(encodeBinary(document)),
                new Uint8Array(encodeMsgpack(document)),
                backend.id === 'native' ? document : undefined,
            )
            if (mismatch) {
                failures++
                console.error(
                    `${scenario.id} #${index} ${backend.id}: ${mismatch} differs from JSON`,
                )
            }
        }
        for (const candidate of candidates) {
            if (candidate.nativeOnly && backend.id !== 'native') continue
            let sum = 0
            for (const document of documents) {
                sum += candidate.decode(
                    backend.binding,
                    candidate.encode(document),
                )
            }
            checksums.set(candidate.id, sum)
        }
        const distinct = new Set(checksums.values())
        if (distinct.size === 1) {
            console.log(
                `ok ${scenario.id} ${backend.id} checksum ${[...distinct][0]}`,
            )
        } else {
            failures++
            console.error(
                `${scenario.id} ${backend.id}: checksums differ`,
                checksums,
            )
        }
    }
}

if (failures > 0) {
    console.error(`${failures} verification failure(s)`)
    process.exit(1)
}
