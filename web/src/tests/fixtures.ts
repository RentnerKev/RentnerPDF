// Shared fixtures (`fixtures/`) for the TypeScript tests.
import { readFileSync } from 'node:fs'
import type {
    DocumentInput,
    LetterheadInput,
    NodeInput,
    PageInput,
} from '../index.ts'

const root = new URL('../../../fixtures/', import.meta.url)

/** A fixture file's bytes, by its path below `fixtures/`. */
export const fixture = (path: string): Uint8Array =>
    new Uint8Array(readFileSync(new URL(path, root)))

/** The bundled Noto Sans Regular. */
export const notoSans = new Uint8Array(
    readFileSync(new URL('../fonts/NotoSans-Regular.ttf', import.meta.url)),
)

interface WireNode {
    readonly t: string
    readonly asset?: number
    readonly children?: readonly WireNode[]
}

interface WireVariant {
    header?: WireNode | NodeInput | null
    footer?: WireNode | NodeInput | null
    letterhead?: { asset?: number; page?: number } | LetterheadInput | null
}

/** A parsed wire page whose nodes and letterheads get their sources. */
type WirePage = Omit<
    PageInput,
    'children' | 'header' | 'footer' | 'first' | 'odd' | 'even' | 'last'
> & {
    children?: WireNode[] | NodeInput[]
    header?: WireNode | NodeInput
    footer?: WireNode | NodeInput
    first?: WireVariant
    odd?: WireVariant
    even?: WireVariant
    last?: WireVariant
}

const withSources = (
    nodes: readonly WireNode[] | undefined,
    assets: readonly Uint8Array[],
): NodeInput[] | undefined =>
    nodes?.map((node) => {
        if (node.t === 'image' || node.t === 'svg') {
            const { asset, ...rest } = node
            const src = assets[asset ?? -1]
            if (src === undefined) throw new Error(`missing asset ${asset}`)
            return { ...rest, src } as NodeInput
        }
        const children = withSources(node.children, assets)
        return (
            children === undefined ? node : { ...node, children }
        ) as NodeInput
    })

/**
 * An IR fixture (`<directory>/<name>.json`, `ir/` by default) as the
 * TypeScript API builds it: image and SVG nodes and letterheads get the bytes listed in
 * `<directory>/<name>.assets.json` as `src`.
 */
export function fixtureDocument(name: string, directory = 'ir'): DocumentInput {
    const wire = JSON.parse(
        new TextDecoder().decode(fixture(`${directory}/${name}.json`)),
    ) as DocumentInput & { pages: WirePage[] }
    let assets: Uint8Array[] = []
    try {
        const paths = JSON.parse(
            new TextDecoder().decode(
                fixture(`${directory}/${name}.assets.json`),
            ),
        ) as string[]
        assets = paths.map(fixture)
    } catch {
        // A fixture without images has no asset list.
    }
    const letterheadSource = (
        letterhead: { asset?: number; page?: number } | null | undefined,
    ): LetterheadInput | null | undefined => {
        if (letterhead === null || letterhead === undefined) return letterhead
        const { asset, ...rest } = letterhead
        const src = assets[asset ?? -1]
        if (src === undefined) throw new Error(`missing asset ${asset}`)
        return { ...rest, src }
    }
    const regionSource = (
        node: WireNode | null | undefined,
    ): NodeInput | null | undefined =>
        node === null || node === undefined
            ? node
            : withSources([node], assets)?.[0]
    // The parsed JSON is ours to change.
    for (const page of wire.pages) {
        page.children = withSources(page.children, assets)
        page.letterhead = letterheadSource(page.letterhead) ?? undefined
        page.header = regionSource(page.header) ?? undefined
        page.footer = regionSource(page.footer) ?? undefined
        for (const key of ['first', 'odd', 'even', 'last'] as const) {
            const variant = page[key]
            if (variant === undefined) continue
            page[key] = {
                ...variant,
                header: regionSource(variant.header),
                footer: regionSource(variant.footer),
                letterhead: letterheadSource(variant.letterhead),
            }
        }
    }
    return wire
}

/** Latin-1 text of a PDF, for searching its uncompressed parts. */
export const pdfText = (pdf: Uint8Array): string =>
    new TextDecoder('latin1').decode(pdf)

/** Number of page objects of a PDF written by krilla (not `/Pages` or `/PageLabel`). */
export const pageCount = (pdf: Uint8Array): number =>
    pdfText(pdf).match(/\/Type\/Page(?![A-Za-z])/g)?.length ?? 0
