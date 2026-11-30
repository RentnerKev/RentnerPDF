import { createElement, type ReactElement, type ReactNode } from 'react'
import { markHost } from '../model/host.ts'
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
import { useRegistry } from './registry.ts'

/*
 * React components for option D. They render a restricted custom-element
 * markup that Rust parses into the IR. React 19 SSR drops non-primitive props
 * on custom elements, so every prop is serialized explicitly: strings and
 * numbers as attributes, `className` → `class`, `style` objects through
 * React's own CSS serialization, booleans as `""`, element props as
 * `<rpdf-slot>` children, columns as JSON, bytes and table data through the
 * per-render registry. `createElement` keeps the custom tags out of the
 * app's global JSX namespace.
 */

function flag(value: boolean | undefined): '' | undefined {
    return value ? '' : undefined
}

export const Document = markHost(function Document({
    title,
    lang,
    author,
    children,
}: DocumentProps<ReactNode>): ReactElement {
    return createElement('rpdf-document', { title, lang, author, children })
}, 'document')

export const Page = markHost(function Page({
    size,
    orientation,
    className,
    style,
    id,
    header,
    footer,
    children,
}: PageProps<ReactNode>): ReactElement {
    return createElement(
        'rpdf-page',
        { size, orientation, className, style, id },
        header === undefined
            ? null
            : createElement('rpdf-slot', { name: 'header' }, header),
        footer === undefined
            ? null
            : createElement('rpdf-slot', { name: 'footer' }, footer),
        children,
    )
}, 'page')

export const View = markHost(function View({
    className,
    style,
    id,
    role,
    children,
}: ViewProps<ReactNode>): ReactElement {
    return createElement('rpdf-view', { className, style, id, role, children })
}, 'view')

export const Text = markHost(function Text({
    className,
    style,
    id,
    role,
    children,
}: TextProps<ReactNode>): ReactElement {
    return createElement('rpdf-text', { className, style, id, role, children })
}, 'text')

export const Span = markHost(function Span({
    className,
    style,
    id,
    children,
}: SpanProps<ReactNode>): ReactElement {
    return createElement('rpdf-span', { className, style, id, children })
}, 'span')

export const Image = markHost(function Image({
    src,
    alt,
    className,
    style,
    id,
}: ImageProps): ReactElement {
    const asset = useRegistry('Image').asset(src)
    return createElement('rpdf-image', { asset, alt, className, style, id })
}, 'image')

function TableComponent<TRow extends object>({
    columns,
    data,
    repeatHeader,
    className,
    style,
    id,
    children,
}: TableProps<ReactNode, TRow>): ReactElement {
    const registry = useRegistry('Table')
    return createElement('rpdf-table', {
        columns: registry.columnsJson(columns),
        data: data === undefined ? undefined : registry.dataSet(data, columns),
        'repeat-header': flag(repeatHeader),
        className,
        style,
        id,
        children,
    })
}
export const Table = markHost(TableComponent, 'table')

export const Row = markHost(function Row({
    header,
    className,
    style,
    id,
    children,
}: RowProps<ReactNode>): ReactElement {
    return createElement('rpdf-row', {
        header: flag(header),
        className,
        style,
        id,
        children,
    })
}, 'row')

export const Cell = markHost(function Cell({
    colSpan,
    className,
    style,
    id,
    children,
}: CellProps<ReactNode>): ReactElement {
    return createElement('rpdf-cell', {
        colspan: colSpan,
        className,
        style,
        id,
        children,
    })
}, 'cell')

export const PageNumber = markHost(function PageNumber(
    _props: PlaceholderProps,
): ReactElement {
    return createElement('rpdf-page-number')
}, 'pageNumber')

export const TotalPages = markHost(function TotalPages(
    _props: PlaceholderProps,
): ReactElement {
    return createElement('rpdf-total-pages')
}, 'totalPages')
