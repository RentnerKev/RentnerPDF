import { readFileSync, writeFileSync } from 'node:fs'

import { decodeRustBytes, readIcuData } from './segmentation-data.ts'
import { compactProperty, rows } from './unicode-table.ts'

const sources = [
    {
        name: 'LINE_RULES',
        file: 'segmenter_break_line_v1.rs.data',
        checksum:
            '212d121241e365af0a8794a138d92b6e4d11795a9aecbf8f45bc2deeab252348',
    },
    {
        name: 'GRAPHEME_RULES',
        file: 'segmenter_break_grapheme_cluster_v1.rs.data',
        checksum:
            '4a1ed0cc11e7c7fb3195395044e4614cc21d193619d0a60b6a7a29f888357d79',
    },
]

const args = Bun.argv.slice(2)
if (args.length > 1 || (args.length === 1 && args[0] !== '--check'))
    throw new Error(
        'Usage: bun --no-env-file scripts/generate-segmentation-rules.ts [--check]',
    )

function field(source: string, name: string): number {
    const value = new RegExp(`\\b${name}: (\\d+)u(?:8|32)\\b`).exec(source)?.[1]
    if (value === undefined) throw new Error(`Missing ICU4X field ${name}`)
    return Number(value)
}

// Decode ICU's Small CodePointTrie once during generation.
function propertyMap(
    indexBytes: Uint8Array,
    data: Uint8Array,
    highStart: number,
) {
    if (indexBytes.length % 2 !== 0 || data.length < 2)
        throw new Error('Invalid ICU4X CodePointTrie')
    const index = new DataView(
        indexBytes.buffer,
        indexBytes.byteOffset,
        indexBytes.byteLength,
    )
    const entry = (offset: number) => index.getUint16(offset * 2, true)

    return (code: number): number => {
        if (code < 0x1000) return dataAt(data, entry(code >> 6) + (code & 63))
        if (code >= highStart) return dataAt(data, data.length - 2)

        const level2 = entry(64 + (code >> 14))
        const level3 = entry(level2 + ((code >> 9) & 31))
        const block = (code >> 4) & 31
        let dataOffset: number
        if ((level3 & 0x8000) === 0) {
            dataOffset = entry(level3 + block)
        } else {
            // Groups of eight 18-bit offsets share one word for their high bits.
            const group = (level3 & 0x7fff) + (block >> 3) * 9
            const withinGroup = block & 7
            const high = (entry(group) << (2 + 2 * withinGroup)) & 0x30000
            dataOffset = high | entry(group + 1 + withinGroup)
        }
        return dataAt(data, dataOffset + (code & 15))
    }
}

function dataAt(data: Uint8Array, offset: number): number {
    const value = data[offset]
    if (value === undefined) throw new Error('Invalid ICU4X property offset')
    return value
}

function rules({ name, file, checksum }: (typeof sources)[number]): string {
    const source = readIcuData(file, checksum)
    if (!source.includes('TrieType::Small'))
        throw new Error(`Missing Small CodePointTrie in ${file}`)
    const [index, properties, states] = Array.from(
        source.matchAll(/b"((?:[^"\\]|\\.)*)"/g),
        (match) => decodeRustBytes(match[1] ?? ''),
    )
    if (!index || !properties || !states)
        throw new Error(`Missing ICU4X rule arrays in ${file}`)
    const width = field(source, 'property_count')
    const lastCodepoint = field(source, 'last_codepoint_property')
    const complex = field(source, 'complex_property')
    if (
        states.length !== width * width ||
        states.some(
            (state) =>
                state < 253 && (state < 120 ? state : state - 120) >= width,
        )
    )
        throw new Error(`Invalid ICU4X transition table in ${file}`)

    const at = propertyMap(index, properties, field(source, 'high_start'))
    const table = new Uint8Array(0x110000)
    for (let code = 0; code < table.length; code++) {
        const property = at(code)
        if (property > lastCodepoint)
            throw new Error(`Invalid ICU4X code point property in ${file}`)
        table[code] = property
    }
    if (name === 'LINE_RULES' && table.subarray(0, 128).includes(complex))
        throw new Error(
            'ASCII line rules unexpectedly require dictionary breaks',
        )
    if (name === 'GRAPHEME_RULES') {
        for (const [left, before] of table.subarray(0, 128).entries())
            for (const [right, after] of table.subarray(0, 128).entries()) {
                const action = states[before * width + after]
                const matches =
                    left === 13 && right === 10
                        ? action === 255
                        : action === 253 || action === 254
                if (!matches)
                    throw new Error(
                        'ASCII grapheme pair differs from fast path',
                    )
            }
    }
    return [
        '#[rustfmt::skip]',
        `pub(super) static ${name}: Rules = Rules {`,
        `    properties: ${compactProperty(table, '    ')},`,
        '    states: &[',
        rows(Array.from(states), 24, String),
        '    ],',
        `    width: ${width},`,
        `    last_codepoint: ${lastCodepoint},`,
        `    start: ${field(source, 'sot_property')},`,
        `    end: ${field(source, 'eot_property')},`,
        `    complex: ${complex},`,
        '};',
    ].join('\n')
}

const output = new URL(
    '../core/crates/rentnerpdf/src/text/segmentation/tables.rs',
    import.meta.url,
)
const generated = [
    '// Generated from ICU4X 2.4.0 segmentation data (Unicode-3.0, see THIRD_PARTY_NOTICES.md).',
    '// Set RENTNERPDF_ICU_SEGMENTER_DATA_DIR to the extracted crate data directory.',
    '// Regenerate with bun --no-env-file scripts/generate-segmentation-rules.ts.',
    '',
    'use super::{Property, Rules};',
    '',
    ...sources.flatMap((source) => [rules(source), '']),
].join('\n')

if (args[0] === '--check') {
    if (readFileSync(output, 'utf8').replace(/\r\n/g, '\n') !== generated)
        throw new Error('Generated segmentation rules differ')
} else {
    writeFileSync(output, generated)
}
