import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { deflateRawSync } from 'node:zlib'

// Writes core/assets/glyphs/glyphlist.deflate, the form of glyphlist.txt that
// is part of the engine. A Rust test compares the two files. Run
// `bun scripts/pack-glyph-names.ts` after a change to the list.
//
// The packed list has the order of the code points, in which neighboring
// names resemble each other: that saves a third of the bytes. A line is a
// name and how its code point follows from the line before:
//
//     name          the next code point, which is 0 for the first line
//     name,         the same code point, for which the line before is preferred
//     name;3f       this many code points further, in hexadecimal digits
//     name 5d3 5b2  a text of several code points, apart from the others

function file(name: string) {
    return fileURLToPath(
        new URL(`../core/assets/glyphs/${name}`, import.meta.url),
    )
}

const names = readFileSync(file('glyphlist.txt'), 'utf8')
    .split(/\r?\n/)
    .filter((line) => line && !line.startsWith('#'))
    .map((line) => {
        const [name = '', value = ''] = line.split(';')
        const codes = value
            .replace(/\*$/, '')
            .split(' ')
            .map((code) => Number.parseInt(code, 16))
        return { name, codes, isPreferred: value.endsWith('*') }
    })
    // The sort is stable, and the list has the byte order of the names.
    .toSorted(
        (a, b) =>
            a.codes[0]! - b.codes[0]! ||
            a.codes.length - b.codes.length ||
            Number(b.isPreferred) - Number(a.isPreferred),
    )

let last = -1
const lines = names.map(({ name, codes }) => {
    if (codes.length > 1)
        return [name, ...codes.map((code) => code.toString(16))].join(' ')
    const step = codes[0]! - last
    last = codes[0]!
    if (step === 1) return name
    return step === 0 ? `${name},` : `${name};${step.toString(16)}`
})
const source = lines.join('\n')
const packed = deflateRawSync(source, { level: 9, memLevel: 9 })
writeFileSync(file('glyphlist.deflate'), packed)
console.log(`${source.length} characters in ${packed.length} bytes`)
