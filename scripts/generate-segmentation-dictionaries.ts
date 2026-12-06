import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { decodeRustBytes, readIcuData } from './segmentation-data.ts'

// Run with bun --no-env-file scripts/generate-segmentation-dictionaries.ts [--check]
// RENTNERPDF_ICU_SEGMENTER_DATA_DIR points to the icu_segmenter_data 2.4.0 data directory.
const args = Bun.argv.slice(2)
if (args.length > 1 || (args.length === 1 && args[0] !== '--check'))
    throw new Error(
        'Usage: bun --no-env-file scripts/generate-segmentation-dictionaries.ts [--check]',
    )
const check = args[0] === '--check'
const source = readIcuData(
    'segmenter_dictionary_extended_v2.rs.data',
    '689a5800da82b3d20b52cc64fa92b2e77d6749c3e2946cfcd3b2e4a2a829cf5a',
)
const output = join(
    import.meta.dir,
    '../core/crates/rentnerpdf/src/text/segmentation/dictionaries',
)

// The baked provider's language keys index these payloads in sequence.
// Each payload contains an alphabet inversion list and a ZeroTrie.
const languages = ['my', 'km', 'lo', 'th']
const marker = 'zerovec::ZeroVec::from_bytes_unchecked(b"'
const literals: Uint8Array[] = []
let next = 0
for (;;) {
    const start = source.indexOf(marker, next)
    if (start < 0) break

    const content = start + marker.length
    next = content
    while (next < source.length && source[next] !== '"')
        next += source[next] === '\\' ? 2 : 1
    if (next >= source.length)
        throw new Error('Unterminated ICU dictionary byte literal')
    literals.push(decodeRustBytes(source.slice(content, next)))
    next += 1
}

if (literals.length !== languages.length * 2)
    throw new Error('Unexpected ICU dictionary payload count')

if (!check) mkdirSync(output, { recursive: true })
for (const [index, language] of languages.entries()) {
    const alphabet = literals[2 * index]
    const trie = literals[2 * index + 1]
    if (!alphabet || !trie?.length || alphabet.length % 6 !== 0)
        throw new Error(`Invalid ICU dictionary payload for ${language}`)

    // Each alphabet range stores two little-endian BMP code points. The end
    // is exclusive. ICU stores each code point in three bytes.
    const count = alphabet.length / 6
    const header = new Uint8Array(1 + count * 4)
    header[0] = count
    for (let point = 0; point < count * 2; point += 1) {
        const [low, high, upper] = alphabet.subarray(point * 3, 3 * point + 3)
        if (low === undefined || high === undefined || upper !== 0)
            throw new Error(`Invalid alphabet code point for ${language}`)
        header[2 * point + 1] = low
        header[2 * point + 2] = high
    }

    const data = Buffer.concat([header, trie])
    const file = join(output, `${language}.trie`)
    if (check) {
        if (!data.equals(readFileSync(file)))
            throw new Error(
                `Dictionary asset needs regeneration for ${language}`,
            )
    } else writeFileSync(file, data)
}
