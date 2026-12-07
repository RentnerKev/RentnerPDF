import { readChecksummed } from './unicode-data-generator.ts'

export function readIcuData(name: string, checksum: string): string {
    const directory = Bun.env.RENTNERPDF_ICU_SEGMENTER_DATA_DIR
    if (!directory)
        throw new Error(
            'Set RENTNERPDF_ICU_SEGMENTER_DATA_DIR to the data directory of the extracted icu_segmenter_data 2.4.0 crate (https://crates.io/crates/icu_segmenter_data/2.4.0)',
        )
    return readChecksummed(
        directory,
        name,
        checksum,
        `ICU4X data checksum mismatch for ${name}`,
    ).toString('utf8')
}

const escapes = new Map([
    ['0', 0],
    ['t', 9],
    ['n', 10],
    ['r', 13],
    ['"', 34],
    ['\\', 92],
])

/** Decodes the contents of an ASCII Rust byte string in the baked ICU4X data. */
export function decodeRustBytes(literal: string): Uint8Array {
    const bytes = new Uint8Array(literal.length)
    let length = 0
    for (let cursor = 0; cursor < literal.length; cursor++) {
        const char = literal.charCodeAt(cursor)
        if (char !== 92) {
            if (char > 127) throw new Error('Non-ASCII Rust byte string')
            bytes[length++] = char
            continue
        }
        const escape = literal.charAt(++cursor)
        if (escape === 'x') {
            const hex = literal.slice(cursor + 1, cursor + 3)
            if (!/^[\da-f]{2}$/i.test(hex))
                throw new Error('Invalid Rust byte escape')
            bytes[length++] = Number.parseInt(hex, 16)
            cursor += 2
            continue
        }
        const byte = escapes.get(escape)
        if (byte === undefined) throw new Error('Invalid Rust byte escape')
        bytes[length++] = byte
    }
    return bytes.subarray(0, length)
}
