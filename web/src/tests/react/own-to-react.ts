// Test support: turns an own-runtime element tree into the same tree of
// React components, so every corpus document also renders through React.
// Host components map to the React components of the same name; function
// components run inside a React component (the corpus uses neither own
// context nor async components).
import { createElement, Fragment as ReactFragment, type ReactNode } from 'react'
import { hostName } from '../../components/host.ts'
import type { HostName } from '../../components/Types/host.types.ts'
import * as own from '../../index.ts'
import { pageVariantNames } from '../../ir/page-variants.ts'
import { Fragment, isElement } from '../../jsx/element.ts'
import * as components from '../../react/components.ts'

const reactHosts: Record<HostName, (props: never) => ReactNode> = components

/** The components of the package that are functions in both runtimes. */
const functions = new Map<unknown, (props: never) => ReactNode>([
    [own.List, components.List],
    [own.TocEntry, components.TocEntry],
    [own.QrCode, components.QrCode],
    [own.TextField, components.TextField],
    [own.CheckboxField, components.CheckboxField],
    [own.RadioField, components.RadioField],
    [own.SelectField, components.SelectField],
    [own.ListField, components.ListField],
    [own.ButtonField, components.ButtonField],
])

const regionNames = ['header', 'footer'] as const

/** A page's props with its element-valued props converted as well. */
function pageProps(props: Record<string, unknown>): Record<string, unknown> {
    const converted: Record<string, unknown> = { ...props }
    for (const region of regionNames) {
        if (props[region] !== undefined && props[region] !== null) {
            converted[region] = toReact(props[region])
        }
    }
    for (const name of pageVariantNames) {
        const variant = props[name]
        if (typeof variant !== 'object' || variant === null) continue
        const result: Record<string, unknown> = { ...variant }
        for (const region of regionNames) {
            const value = Reflect.get(variant, region)
            if (value !== undefined && value !== null) {
                result[region] = toReact(value)
            }
        }
        converted[name] = result
    }
    return converted
}

/** A data table's props with what the columns' `cell` returns converted. */
function tableProps(props: Record<string, unknown>): Record<string, unknown> {
    const { columns } = props
    if (!Array.isArray(columns)) return { ...props }
    const converted: unknown[] = []
    for (const column of columns as unknown[]) {
        const render: unknown =
            typeof column === 'object' && column !== null
                ? Reflect.get(column, 'cell')
                : undefined
        converted.push(
            typeof render === 'function'
                ? {
                      ...(column as object),
                      cell: (row: unknown, index: number) =>
                          toReact(
                              Reflect.apply(render, undefined, [row, index]),
                          ),
                  }
                : column,
        )
    }
    return { ...props, columns: converted }
}

/** The React tree of an own-runtime node. */
export function toReact(node: unknown): ReactNode {
    if (
        node === null ||
        node === undefined ||
        typeof node === 'boolean' ||
        typeof node === 'string' ||
        typeof node === 'number' ||
        typeof node === 'bigint'
    ) {
        return node as ReactNode
    }
    if (Array.isArray(node)) {
        // Like JSX's static children: no keys needed.
        return createElement(ReactFragment, null, ...node.map(toReact))
    }
    if (!isElement(node)) {
        // eslint-disable-next-line @typescript-eslint/no-base-to-string -- any value describes the failure
        throw new TypeError(`cannot convert ${String(node)} to React`)
    }
    const props = node.props as Record<string, unknown>
    const children = toReact(props.children)
    if (node.type === Fragment) {
        return createElement(ReactFragment, null, children)
    }
    const component = functions.get(node.type)
    if (component !== undefined) {
        return createElement(
            component as (props: object) => ReactNode,
            'children' in props ? { ...props, children } : props,
        )
    }
    const name = hostName(node.type)
    if (name !== undefined) {
        const converted =
            name === 'Page'
                ? pageProps(props)
                : name === 'Table'
                  ? tableProps(props)
                  : { ...props }
        if ('children' in props) converted.children = children
        return createElement(
            reactHosts[name] as (props: object) => ReactNode,
            converted,
        )
    }
    const type = node.type as (props: object) => unknown
    function Converted() {
        return toReact(type(props))
    }
    Object.defineProperty(Converted, 'name', { value: type.name })
    return createElement(Converted)
}
