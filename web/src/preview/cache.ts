// What a preview keeps between revisions. A request lists this content, and
// the answer refers to it by hash instead of sending it again.
import { LruCache } from './lru.ts'
import type {
    Face,
    PreviewOutline,
    PreviewPage,
    Resource,
} from './Types/draw-list.types.ts'

/** Encoded bytes of the pages to keep; decoded ones take several times more. */
const PAGE_BYTES = 8 * 1024 * 1024
/** Pixels of images and encoded bytes of drawings. */
const RESOURCE_BYTES = 96 * 1024 * 1024
/** At least the visible pages and their neighbors stay. */
const MIN_PAGES = 12
const MIN_RESOURCES = 16

function weightOf(resource: Resource, bytes: number): number {
    return resource.kind === 'picture'
        ? resource.bitmap.width * resource.bitmap.height * 4
        : bytes
}

export class PreviewCache {
    readonly pages = new LruCache<PreviewPage>(PAGE_BYTES, MIN_PAGES)
    // Pages hold on to what they draw, so a resource takes its pages along.
    // Its bitmap is left to the collector: the screen may still show it.
    readonly resources = new LruCache<Resource>(
        RESOURCE_BYTES,
        MIN_RESOURCES,
        (evicted) => this.#forgetPagesOf(evicted),
    )
    readonly faces = new Map<string, Face>()
    outline: PreviewOutline = { hash: '0'.repeat(16), items: [] }

    addResource(hash: string, resource: Resource, bytes: number): void {
        this.resources.set(hash, resource, weightOf(resource, bytes))
    }

    addPage(page: PreviewPage): void {
        // Many large images at once do not all fit: a page without its image
        // would keep it alive unnoticed.
        for (const hash of page.resources.keys())
            if (this.resources.get(hash) === undefined) return
        this.pages.set(page.hash, page, page.bytes)
    }

    /** Forgets faces that no kept page draws with, for example old fonts. */
    trimFaces(): void {
        const used = new Set<Face>()
        for (const [, page] of this.pages.latest(this.pages.size)) {
            for (const op of page.ops) if (op.op === 'glyphs') used.add(op.face)
        }
        for (const [key, face] of this.faces)
            if (!used.has(face)) this.faces.delete(key)
    }

    #forgetPagesOf(evicted: Resource): void {
        for (const [hash, page] of this.pages.latest(this.pages.size))
            if ([...page.resources.values()].includes(evicted))
                this.pages.delete(hash)
    }

    clear(): void {
        this.pages.clear()
        this.resources.clear()
        this.faces.clear()
    }
}
