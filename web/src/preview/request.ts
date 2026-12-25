// Writes what `core/src/preview/request.rs` reads: the pages a preview shows
// and the content it has already.
import type { PreviewCache } from './cache.ts'
import type {
    Face,
    PreviewOutline,
    PreviewPage,
    Resource,
} from './Types/draw-list.types.ts'

/** The version of the draw list; `PREVIEW_VERSION` of the engine. */
export const PREVIEW_VERSION = 1

const WANTS_PDF = 1
/**
 * Hashes to list at most, so that requests stay small. A page or image that
 * is not listed is only sent again.
 */
const MAX_PAGES = 64
const MAX_RESOURCES = 128
/** Glyph IDs to list at most: well below the 256 KB the engine accepts. */
const MAX_GLYPHS = 32_000

export interface PageRange {
    readonly first: number
    readonly count: number
}

/** The content a request lists. It stays available until the answer arrives. */
export interface KnownContent {
    readonly outline: PreviewOutline
    readonly pages: ReadonlyMap<string, PreviewPage>
    readonly resources: ReadonlyMap<string, Resource>
    readonly faces: ReadonlyMap<string, Face>
}

class Writer {
    readonly #bytes: number[] = []

    u8(value: number): void {
        this.#bytes.push(value)
    }

    f32(value: number): void {
        const bytes = new Uint8Array(4)
        new DataView(bytes.buffer).setFloat32(0, value, true)
        this.#bytes.push(...bytes)
    }

    count(value: number): void {
        let rest = value
        while (rest >= 0x80) {
            this.u8((rest % 128) | 0x80)
            rest = Math.floor(rest / 128)
        }
        this.u8(rest)
    }

    hex(hash: string): void {
        for (let index = 0; index < hash.length; index += 2)
            this.u8(Number.parseInt(hash.slice(index, index + 2), 16))
    }

    hashes(hashes: Iterable<string>, count: number): void {
        this.count(count)
        for (const hash of hashes) this.hex(hash)
    }

    /** Base64url without padding: safe in JSON, forms and URLs. */
    finish(): string {
        let binary = ''
        for (const byte of this.#bytes) binary += String.fromCharCode(byte)
        return btoa(binary)
            .replaceAll('+', '-')
            .replaceAll('/', '_')
            .replaceAll('=', '')
    }
}

function header(flags: number): Writer {
    const writer = new Writer()
    writer.u8(PREVIEW_VERSION % 256)
    writer.u8(PREVIEW_VERSION >> 8)
    writer.u8(flags)
    return writer
}

/** The pages of `indices` and their neighbors, which a scroll shows next. */
export function pagesAround(indices: readonly number[]): PageRange {
    const first = Math.max(0, Math.min(...indices) - 1)
    return { first, count: Math.max(...indices) + 2 - first }
}

/** Asks for the finished PDF. */
export function pdfRequest(): string {
    return header(WANTS_PDF).finish()
}

/** The content of `cache` and the `current` pages that a request lists. */
export function knownContent(
    cache: PreviewCache,
    current: Iterable<PreviewPage>,
): KnownContent {
    const faces = new Map<string, Face>()
    let glyphs = 0
    for (const [key, face] of cache.faces) {
        glyphs += face.glyphs.size
        if (glyphs <= MAX_GLYPHS) faces.set(key, face)
        else glyphs -= face.glyphs.size
    }
    // A page of a face that is not listed could not be drawn.
    const listed = new Set(faces.values())
    function isDrawable({ ops }: PreviewPage) {
        return ops.every((op) => op.op !== 'glyphs' || listed.has(op.face))
    }
    const pages = new Map<string, PreviewPage>()
    const resources = new Map<string, Resource>()
    for (const page of current) {
        if (isDrawable(page)) pages.set(page.hash, page)
        for (const [hash, resource] of page.resources)
            if (resources.size < MAX_RESOURCES) resources.set(hash, resource)
    }
    for (const [hash, page] of cache.pages.latest(MAX_PAGES - pages.size))
        if (isDrawable(page)) pages.set(hash, page)
    const count = MAX_RESOURCES - resources.size
    for (const [hash, resource] of cache.resources.latest(count))
        resources.set(hash, resource)
    return { outline: cache.outline, pages, resources, faces }
}

/** Asks for the pages of `range`, with letterheads at `scale` pixels per point. */
export function pagesRequest(
    { first, count }: PageRange,
    scale: number,
    known: KnownContent,
): string {
    const writer = header(0)
    writer.f32(scale)
    writer.count(first)
    writer.count(count)
    writer.hex(known.outline.hash)
    writer.hashes(known.pages.keys(), known.pages.size)
    writer.hashes(known.resources.keys(), known.resources.size)
    writer.count(known.faces.size)
    for (const [key, { glyphs }] of known.faces) {
        writer.hex(key)
        const ids = [...glyphs.keys()].toSorted((a, b) => a - b)
        writer.count(ids.length)
        let last = 0
        for (const id of ids) {
            writer.count(id - last)
            last = id
        }
    }
    return writer.finish()
}
