// The committed form of a corpus document, as the engine receives it: the IR
// JSON with `asset` indices and, in index order, the fixture files of its
// images (fixtures/documents/<name>.json and <name>.assets.json).
import { encodeDocument } from '../../engine/encode.ts'
import { renderToIr } from '../../jsx/evaluate.ts'
import type { PdfElement } from '../../jsx/Types/element.ts'
import { corpusImagePath } from './images.ts'
import type { CorpusWire } from './Types/corpus.ts'

export async function corpusWire(element: PdfElement): Promise<CorpusWire> {
    const { ir, assets } = encodeDocument(await renderToIr(element))
    return {
        ir: JSON.parse(new TextDecoder().decode(ir)) as unknown,
        assets: assets.map(corpusImagePath),
    }
}
