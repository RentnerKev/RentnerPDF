// Reads the draw list of `core/src/preview/encode.rs`.
import type {
    PdfOutlineItem,
    PdfPageLink,
} from '../viewer/Types/viewer.types.ts'
import type { PreviewCache } from './cache.ts'
import { readOperation } from './operations.ts'
import { ListReader } from './reader.ts'
import { browser } from './surface.ts'
import type {
    DrawList,
    Face,
    Op,
    OperationTables,
    PageElement,
    PreviewPage,
    Resource,
} from './Types/draw-list.types.ts'
import type { KnownContent } from './Types/request.types.ts'

/** The kinds of fields by their number in the draw list. */
const fieldTypes = ['text', 'checkbox', 'radio'] as const

const noTables: OperationTables = { faces: [], resources: [] }

// Like the PDF, without the orientation of the file's EXIF data.
async function decodeImage(
    data: Uint8Array<ArrayBuffer>,
    scale = Infinity,
): Promise<Resource> {
    return {
        kind: 'picture',
        scale,
        bitmap: await browser.createImageBitmap(new Blob([data]), {
            imageOrientation: 'none',
        }),
    } as const
}

/** The operations of a drawing; the images inside need decoding first. */
async function readGraphic(reader: ListReader): Promise<Op[]> {
    const ops: Op[] = []
    while (!reader.done) {
        const start = reader.offset
        const code = reader.u8()
        /* eslint-disable no-await-in-loop -- the operations follow each other */
        if (code === 12) {
            const mask = await readGraphic(new ListReader(reader.block()))
            ops.push({ op: 'mask', ops: mask })
        } else if (code === 13) {
            const rect = reader.rect()
            const resource = await decodeImage(reader.block())
            ops.push({ op: 'resource', resource, rect })
        } else ops.push(readOperation(reader, code, start, noTables))
        /* eslint-enable no-await-in-loop */
    }
    return ops
}

async function readResource(
    kind: number,
    data: Uint8Array<ArrayBuffer>,
): Promise<Resource> {
    if (kind === 1 || kind === 4)
        return decodeImage(data, kind === 4 ? 0 : undefined)
    // Copies, so the rest of the answer can go.
    const reader = new ListReader(data.slice())
    if (kind === 2) {
        const width = reader.f32()
        const height = reader.f32()
        return {
            kind: 'graphic',
            width,
            height,
            area: reader.rect(),
            ops: await readGraphic(reader),
        }
    }
    if (kind !== 3) throw new Error(`unknown resource kind ${kind}`)
    const page = reader.count()
    const file = data.slice(reader.offset)
    return { kind: 'pdf', page, file, bitmap: undefined, scale: 0 }
}

/** `data-line-item` is `lineItem`, like in the DOM. */
function datasetName(name: string): string {
    return name.replaceAll(/-([a-z])/g, (_, letter: string) =>
        letter.toUpperCase(),
    )
}

function readOutline(reader: ListReader): readonly PdfOutlineItem[] {
    interface Node extends PdfOutlineItem {
        readonly children: Node[]
    }
    const roots: Node[] = []
    const path: { level: number; node: Node }[] = []
    const entries = reader.list(() => ({
        title: reader.text(),
        level: reader.u8(),
        page: reader.count(),
        left: reader.f32(),
        top: reader.f32(),
    }))
    for (const { level, ...entry } of entries) {
        const node: Node = { ...entry, children: [] }
        while ((path.at(-1)?.level ?? 0) >= level && path.length > 0) path.pop()
        const parent = path.at(-1)
        if (parent === undefined) roots.push(node)
        else parent.node.children.push(node)
        path.push({ level, node })
    }
    return roots
}

function readPage(
    hash: string,
    data: Uint8Array<ArrayBuffer>,
    face: (key: string) => Face,
    resource: (hash: string) => Resource,
): PreviewPage {
    const reader = new ListReader(data)
    const faces = reader.list(() => face(reader.hex(8)))
    const named = reader.list(() => {
        const key = reader.hex(16)
        return [key, resource(key)] as const
    })
    const tables = { faces, resources: named.map(([, value]) => value) }
    // The bytes of paths are kept for comparisons; a copy of this page alone
    // lets go of the rest of the answer.
    const content = new ListReader(reader.block().slice())
    const ops: Op[] = []
    while (!content.done) {
        const start = content.offset
        ops.push(readOperation(content, content.u8(), start, tables))
    }
    return {
        hash,
        ops,
        resources: new Map(named),
        bytes: data.byteLength,
        links: reader.list((): PdfPageLink => {
            const area = reader.box()
            return reader.u8() === 0
                ? { ...area, href: reader.text() }
                : {
                      ...area,
                      page: reader.count(),
                      left: reader.f32(),
                      top: reader.f32(),
                  }
        }),
        elements: reader.list((): PageElement => {
            const area = reader.box()
            const flags = reader.u8()
            const id = (flags & 1) === 0 ? {} : { id: reader.text() }
            const shape = (flags & 2) === 0 ? {} : { shape: reader.matrix() }
            const dataset = Object.fromEntries(
                reader.list(() => [datasetName(reader.text()), reader.text()]),
            )
            return { ...area, ...id, ...shape, dataset }
        }),
        fields: reader.list(() => {
            const area = reader.box()
            const name = reader.text()
            const label = reader.text()
            const type = fieldTypes[reader.u8()] ?? 'text'
            const value =
                type === 'text' ? reader.text() : reader.u8() === 1 ? 'Yes' : ''
            return { ...area, name, label, type, value, readOnly: true }
        }),
        texts: reader.list(() => ({
            ...reader.turnedBox(),
            text: reader.text(),
        })),
        comments: reader.list(() => ({ ...reader.box(), text: reader.text() })),
    }
}

function find<T>(kind: string, value: T | undefined): T {
    if (value === undefined)
        throw new Error(`the preview refers to a missing ${kind}`)
    return value
}

/**
 * Reads an answer and adds its content to `cache`. What the answer leaves out
 * comes from `known`, the content its request listed.
 */
export async function decodeDrawList(
    bytes: Uint8Array<ArrayBuffer>,
    known: KnownContent,
    cache: PreviewCache,
): Promise<DrawList> {
    const reader = new ListReader(bytes)
    // The mark and the version, which the caller has checked.
    reader.take(6)
    const sizes = reader
        .list(() => {
            const count = reader.count()
            const size = { width: reader.f32(), height: reader.f32() }
            return Array.from({ length: count }, () => size)
        })
        .flat()
    const outlineHash = reader.hex(8)
    const outline =
        reader.u8() === 1
            ? { hash: outlineHash, items: readOutline(reader) }
            : known.outline
    const faces = new Map<string, Face>()
    const faceCount = reader.count()
    for (let index = 0; index < faceCount; index++) {
        const key = reader.hex(8)
        const metrics = {
            unitsPerEm: reader.f32(),
            ascent: reader.f32(),
            descent: reader.f32(),
        }
        const face = known.faces.get(key) ??
            cache.faces.get(key) ?? { key, ...metrics, glyphs: new Map() }
        for (const [id, glyph] of reader.list(
            () => [reader.count(), reader.outline()] as const,
        )) {
            // Another answer may have brought the glyph; keep its path.
            if (!face.glyphs.has(id)) face.glyphs.set(id, glyph)
        }
        faces.set(key, face)
        cache.faces.set(key, face)
    }
    const received = await Promise.all(
        reader
            .list(() => {
                const hash = reader.hex(16)
                const kind = reader.u8()
                const data = reader.block()
                const cached = cache.resources.get(hash)
                return {
                    hash,
                    data,
                    resource: cached ?? readResource(kind, data),
                }
            })
            .map(async ({ hash, data, resource }) => ({
                hash,
                bytes: data.byteLength,
                resource: await resource,
            })),
    )
    const resources = new Map<string, Resource>()
    for (const { hash, bytes: size, resource } of received) {
        resources.set(hash, resource)
        cache.addResource(hash, resource, size)
    }
    const pages = new Map(
        reader.list(() => {
            const index = reader.count()
            const hash = reader.hex(8)
            const page =
                reader.u8() === 1
                    ? readPage(
                          hash,
                          reader.block(),
                          (key) =>
                              find(
                                  'font',
                                  faces.get(key) ?? known.faces.get(key),
                              ),
                          (key) =>
                              find(
                                  'resource',
                                  resources.get(key) ??
                                      known.resources.get(key),
                              ),
                      )
                    : find('page', known.pages.get(hash))
            return [index, page] as const
        }),
    )
    cache.outline = outline
    // The first page last: whoever reads on from there finds it and the next.
    for (const page of [...pages.values()].toReversed()) cache.addPage(page)
    return { sizes, outline, pages }
}
