import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { deflateRawSync } from 'node:zlib'

// Writes core/assets/glyphs/glyphlist.deflate, the form of glyphlist.txt that
// is part of the engine. A Rust test compares the two files. Run
// `bun scripts/pack-glyph-names.ts` after a change to the list.

const file = (name: string) =>
    fileURLToPath(new URL(`../core/assets/glyphs/${name}`, import.meta.url))

const source = readFileSync(file('glyphlist.txt'), 'utf8').replaceAll('\r', '')
const packed = deflateRawSync(source, { level: 9, memLevel: 9 })
writeFileSync(file('glyphlist.deflate'), packed)
console.log(`${source.length} characters in ${packed.length} bytes`)
