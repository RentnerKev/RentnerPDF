import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { basename, extname } from 'node:path'
import { fileURLToPath } from 'node:url'
import { woff } from '../web/src/tests/fonts/woff.ts'
import { woff2 } from '../web/src/tests/fonts/woff2.ts'

// Packs test fonts of the repository as WOFF and WOFF2 files for the Rust
// tests and as seeds of the `font` fuzz target: bun scripts/generate-web-fonts.ts
// The tests compare the unpacked files with the fonts, so another version of
// the compressors may write other bytes.
const fonts = new URL('../fixtures/fonts/', import.meta.url)
const target = new URL('web/', fonts)
mkdirSync(target, { recursive: true })

function write(source: string, extension: string, bytes: Uint8Array): void {
    const name = `${basename(source, extname(source))}${extension}`
    writeFileSync(new URL(name, target), bytes)
    console.log(
        `${fileURLToPath(new URL(name, target))}: ${bytes.length} bytes`,
    )
}

function read(source: string): Uint8Array {
    return new Uint8Array(readFileSync(new URL(source, fonts)))
}

for (const source of [
    // Static and variable TrueType outlines, CFF and CFF2.
    'NotoSansHebrew-Regular.ttf',
    'OpenSans-Variable-Subset.ttf',
    'NotoSansSC-Subset.otf',
    'fontations/cantarell_vf_trimmed.ttf',
])
    write(source, '.woff2', woff2(read(source)))
write(
    'NotoSansHebrew-Regular.ttf',
    '.woff',
    woff(read('NotoSansHebrew-Regular.ttf')),
)
// Not compressed: changes of single bytes reach the tables when it is fuzzed.
write(
    'fontations/glyf_components.ttf',
    '-stored.woff2',
    woff2(read('fontations/glyf_components.ttf'), { stored: true }),
)
