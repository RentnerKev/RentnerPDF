// The documents the TypeScript API builds and renders. They are the IR from
// ir.generated.ts with one difference: image nodes carry their bytes in
// `src`. Bytes never travel inside the JSON (D-06); the engine's encoder
// moves them into separate asset buffers and writes their index (`asset`).
import type {
    CellNode,
    Document,
    ImageNode,
    Page,
    RowNode,
    TableNode,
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

/** A table cell whose content may contain image nodes with bytes. */
export type CellNodeInput = Omit<CellNode, 'children'> & {
    children?: NodeInput[]
}

/** A table row of cells. */
export type RowNodeInput = Omit<RowNode, 'children'> & {
    children?: ({ t: 'cell' } & CellNodeInput)[]
}

/** A table whose cells may contain image nodes with bytes. */
export type TableNodeInput = Omit<TableNode, 'children'> & {
    children?: ({ t: 'row' } & RowNodeInput)[]
}

/** A content node; `t` selects the kind. */
export type NodeInput =
    | ({ t: 'view' } & ViewNodeInput)
    | ({ t: 'text' } & TextNode)
    | ({ t: 'image' } & ImageNodeInput)
    | ({ t: 'table' } & TableNodeInput)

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
