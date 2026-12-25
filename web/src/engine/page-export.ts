// The input of a page export or merge as it crosses into an engine: the bytes
// of the sources and three numbers for every entry of a selection.
import type { PdfSource } from '../ir/Types/input.types.ts'
import { engineError } from './errors.ts'
import type { MergeSource, PageSelection } from './Types/page-export.types.ts'

/** The bytes of the PDF to export from. */
export function pdfSourceBytes(source: PdfSource): Uint8Array {
    if (source instanceof Uint8Array) return source
    if (source instanceof ArrayBuffer) return new Uint8Array(source)
    throw new TypeError(
        'the source must be the bytes of a PDF (Uint8Array or ArrayBuffer)',
    )
}

/** The engine reads page indices as 32-bit numbers. */
function isIndex(value: unknown): value is number {
    return (
        Number.isInteger(value) && Number(value) >= 0 && Number(value) < 2 ** 32
    )
}

const rotations: ReadonlySet<unknown> = /* @__PURE__ */ new Set([
    0, 90, 180, 270,
])

function check(valid: boolean, message: string, path: string): void {
    if (!valid) throw engineError('INVALID_PAGE_SELECTION', message, path)
}

/** The fields of an entry, none of them checked yet. */
interface EntryFields {
    readonly pageIndex?: unknown
    readonly from?: unknown
    readonly to?: unknown
    readonly rotate?: unknown
}

/**
 * The first page, the last page and the rotation of every entry in one list.
 * The engine compares them with the pages of the source.
 */
export function pageEntries(
    pages: readonly PageSelection[],
    list = 'pages',
): number[] {
    check(Array.isArray(pages), 'pages must be an array', list)
    return pages.flatMap((entry, position) => {
        const fields: EntryFields =
            typeof entry === 'object' && entry !== null
                ? entry
                : { pageIndex: entry }
        const { pageIndex, from = pageIndex, to = pageIndex } = fields
        const { rotate = 0 } = fields
        const path = `${list}[${position}]`
        check(
            isIndex(from) && isIndex(to),
            'select a page by its index from 0, as { pageIndex } or as { from, to }',
            path,
        )
        check(rotations.has(rotate), 'rotate must be 0, 90, 180 or 270', path)
        return [from, to, rotate].map(Number)
    })
}

/**
 * The files to merge and the numbers of `Backend.mergePdfs`. A file that
 * appears several times crosses into the engine once.
 */
export function mergeParts(sources: readonly MergeSource[]): {
    readonly files: Uint8Array[]
    readonly parts: number[]
} {
    check(Array.isArray(sources), 'sources must be an array', 'sources')
    const files = new Map<PdfSource, number>()
    const bytes: Uint8Array[] = []
    const parts = sources.flatMap((source, position) => {
        const { pdf, pages } =
            typeof source === 'object' && source !== null && 'pdf' in source
                ? source
                : { pdf: source, pages: undefined }
        let file = files.get(pdf)
        if (file === undefined) {
            file = bytes.push(pdfSourceBytes(pdf)) - 1
            files.set(pdf, file)
        }
        if (pages === undefined) return [file, 0]
        const list = `sources[${position}].pages`
        const entries = pageEntries(pages, list)
        check(entries.length > 0, 'select at least one page to export', list)
        return [file, entries.length / 3, ...entries]
    })
    return { files: bytes, parts }
}
