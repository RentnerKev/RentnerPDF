import type { PdfNode } from '../jsx/Types/element.ts'
import { host } from './host.ts'
import type {
    DocumentProps,
    PageProps,
    TextProps,
    ViewProps,
} from './Types/props.ts'

/** The root of every document: metadata and `Page` children. */
export const Document = host<DocumentProps<PdfNode>>('Document')

/** A page: size, orientation and page box styling (`p-page` for margins). */
export const Page = host<PageProps<PdfNode>>('Page')

/** A generic box: block, flex or grid container. */
export const View = host<ViewProps<PdfNode>>('View')

/** A paragraph of text; its string and number children are concatenated. */
export const Text = host<TextProps<PdfNode>>('Text')
