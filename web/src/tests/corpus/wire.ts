// The committed form of a corpus document, as the engine receives it: the IR
// JSON with `asset` indices and, in index order, the fixture files of its
// images (fixtures/documents/<name>.json and <name>.assets.json). The
// buffers of the columnar channel are committed as
// fixtures/channel/<name>.text, .ends and .values, and the drawings of QR
// codes as <name>.<index>.svg.
import { encodeDocument } from '../../engine/encode.ts'
import type { DataChannel } from '../../engine/Types/channel.types.ts'
import { renderToIr } from '../../jsx/evaluate.ts'
import type { PdfElement } from '../../jsx/Types/element.types.ts'
import { corpusImagePath } from './images.ts'
import type { CorpusChannelPath, CorpusWire } from './Types/corpus.types.ts'

/** The path of a drawing that a component has made, such as a QR code. */
function drawingPath(
    name: string,
    index: number,
    buffer: Uint8Array,
): CorpusChannelPath {
    if (!new TextDecoder().decode(buffer).startsWith('<svg ')) {
        throw new Error('the asset is not a corpus image (use corpusImage())')
    }
    return `channel/${name}.${index}.svg`
}

export async function corpusWire(
    name: string,
    element: PdfElement,
): Promise<CorpusWire> {
    const { ir, assets } = encodeDocument(await renderToIr(element))
    const parsed = JSON.parse(new TextDecoder().decode(ir)) as {
        channel?: DataChannel
    }
    const buffers = new Map<number, CorpusChannelPath>()
    for (const field of ['text', 'ends', 'values'] as const) {
        const index = parsed.channel?.[field]
        if (index !== undefined) buffers.set(index, `channel/${name}.${field}`)
    }
    const channel = new Map<CorpusChannelPath, Uint8Array>()
    const paths = assets.map((buffer, index) => {
        const image = corpusImagePath(buffer)
        if (image !== undefined) return image
        const path = buffers.get(index) ?? drawingPath(name, index, buffer)
        channel.set(path, buffer)
        return path
    })
    return { ir: parsed, assets: paths, channel }
}
