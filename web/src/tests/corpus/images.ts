// Images of the corpus documents: synthetic files below `fixtures/images`.
// Each file is read once, so every use of a path is the same buffer: one
// asset in the encoded document, and the generator can name its file in
// `fixtures/documents/<name>.assets.json`.
import { fixture } from '../fixtures.ts'
import type { CorpusImagePath } from './Types/corpus.types.ts'

const buffers = new Map<CorpusImagePath, Uint8Array>()

/** The bytes of a fixture image; the same path always returns the same buffer. */
export function corpusImage(path: CorpusImagePath): Uint8Array {
    let buffer = buffers.get(path)
    if (buffer === undefined) {
        buffer = fixture(path)
        buffers.set(path, buffer)
    }
    return buffer
}

/** The fixture path of a buffer returned by {@link corpusImage}. */
export function corpusImagePath(buffer: Uint8Array): CorpusImagePath {
    for (const [path, candidate] of buffers) {
        if (candidate === buffer) return path
    }
    throw new Error('the asset is not a corpus image (use corpusImage())')
}
