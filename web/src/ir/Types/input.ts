// The documents the TypeScript API builds and renders. They are the IR from
// ir.generated.ts with one difference: image nodes carry their bytes in
// `src`. Bytes never travel inside the JSON (D-06); the engine's encoder
// moves them into separate asset buffers and writes their index (`asset`).
import type {
    Document,
    ImageNode,
    Page,
    TextNode,
    ViewNode,
} from '../ir.generated.ts'

/** Image bytes: PNG, JPEG, GIF (first frame) or WebP. */
export type ImageSource = Uint8Array | ArrayBuffer

/** An image node with its bytes; the encoder replaces `src` with `asset`. */
export type ImageNodeInput = Omit<ImageNode, 'asset'> & {
    readonly src: ImageSource
}

/** A view node whose subtree may contain image nodes with bytes. */
export type ViewNodeInput = Omit<ViewNode, 'children'> & {
    children?: NodeInput[]
}

/** A content node; `t` selects the kind. */
export type NodeInput =
    | ({ t: 'view' } & ViewNodeInput)
    | ({ t: 'text' } & TextNode)
    | ({ t: 'image' } & ImageNodeInput)

/** A page whose content may contain image nodes with bytes. */
export type PageInput = Omit<Page, 'children'> & { children?: NodeInput[] }

/**
 * A document to render, as the factories and JSX build it; `v` defaults to
 * the IR version this package writes.
 */
export type DocumentInput = Omit<Document, 'v' | 'pages'> & {
    v?: number
    pages: PageInput[]
}
