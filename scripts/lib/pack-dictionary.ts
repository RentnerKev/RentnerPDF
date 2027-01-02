import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { brotliCompressSync, constants } from 'node:zlib'
import type { dictionaryFiles } from '../../web/src/wasm/dictionaries.ts'

const languages: Readonly<Record<(typeof dictionaryFiles)[number], string>> = {
    'rentnerpdf_dictionary_thai.bin': 'th',
    'rentnerpdf_dictionary_lao.bin': 'lo',
    'rentnerpdf_dictionary_khmer.bin': 'km',
    'rentnerpdf_dictionary_myanmar.bin': 'my',
}

/**
 * A dictionary as the engine for browsers takes it: its length in four bytes,
 * then a Brotli stream, which the engine unpacks itself. Servers often send
 * files of an unknown type as they are.
 */
export function packDictionary(
    core: string,
    file: keyof typeof languages,
): Buffer {
    const dictionary = readFileSync(
        join(
            core,
            'src/text/segmentation/dictionaries',
            `${languages[file]}.trie`,
        ),
    )
    const length = Buffer.alloc(4)
    length.writeUInt32LE(dictionary.length)
    const packed = brotliCompressSync(dictionary, {
        params: {
            [constants.BROTLI_PARAM_QUALITY]: constants.BROTLI_MAX_QUALITY,
            [constants.BROTLI_PARAM_SIZE_HINT]: dictionary.length,
        },
    })
    return Buffer.concat([length, packed])
}
