import { type HostTag, markHost } from '../model/host.ts'
import type {
    CellProps,
    DocumentProps,
    ImageProps,
    PageProps,
    PlaceholderProps,
    RowProps,
    SpanProps,
    TableProps,
    TextProps,
    ViewProps,
} from '../model/props.ts'
import type { PdfElement, PdfNode } from './element.ts'

function host<P>(tag: HostTag): (props: P) => PdfElement {
    return markHost((_props: P): PdfElement => {
        throw new Error(
            `<${tag}> is a RentnerPDF primitive; render it with JSX inside render()`,
        )
    }, tag)
}

export const Document = host<DocumentProps<PdfNode>>('document')
export const Page = host<PageProps<PdfNode>>('page')
export const View = host<ViewProps<PdfNode>>('view')
export const Text = host<TextProps<PdfNode>>('text')
export const Span = host<SpanProps<PdfNode>>('span')
export const Image = host<ImageProps>('image')
export const Table = host('table') as <TRow extends object>(
    props: TableProps<PdfNode, TRow>,
) => PdfElement
export const Row = host<RowProps<PdfNode>>('row')
export const Cell = host<CellProps<PdfNode>>('cell')
export const PageNumber = host<PlaceholderProps>('pageNumber')
export const TotalPages = host<PlaceholderProps>('totalPages')
