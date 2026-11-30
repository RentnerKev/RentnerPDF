import type { ReactNode } from 'react'
import {
    appendBuilt,
    type Built,
    buildHost,
    finishDocument,
} from '../ir/build.ts'
import { createRegistry, type RenderRegistry } from '../ir/registry.ts'
import { hostTagOf } from '../model/host.ts'
import type { IrDocument } from '../model/ir.ts'

const ELEMENT_TYPES = new Set([
    Symbol.for('react.transitional.element'),
    Symbol.for('react.element'),
])
const FRAGMENT = Symbol.for('react.fragment')
const MEMO = Symbol.for('react.memo')
const FORWARD_REF = Symbol.for('react.forward_ref')

interface ReactElementShape {
    readonly $$typeof: symbol
    readonly type: unknown
    readonly props: Record<string, unknown>
}

interface ExoticType {
    readonly $$typeof?: symbol
    readonly type?: unknown
    readonly render?: (props: unknown, ref: null) => ReactNode
}

function isReactElement(value: unknown): value is ReactElementShape {
    return (
        typeof value === 'object' &&
        value !== null &&
        ELEMENT_TYPES.has((value as { $$typeof?: symbol }).$$typeof as symbol)
    )
}

/**
 * Option B (Satori-style): walks React elements and calls function components
 * directly, without React's renderer. Hooks throw ("Invalid hook call"),
 * context providers and Suspense are unsupported, rendering is synchronous.
 */
export function walkToIr(element: ReactNode): {
    ir: IrDocument
    assets: Uint8Array[]
} {
    const registry = createRegistry()
    const root: Built[] = []
    collect(element, registry, root)
    return { ir: finishDocument(root, registry), assets: registry.assets }
}

function resolveList(node: unknown, registry: RenderRegistry): Built[] {
    const out: Built[] = []
    collect(node, registry, out)
    return out
}

function collect(node: unknown, registry: RenderRegistry, out: Built[]): void {
    if (node === null || node === undefined || typeof node === 'boolean') return
    if (typeof node === 'string') return appendBuilt(out, node)
    if (typeof node === 'number' || typeof node === 'bigint') {
        return appendBuilt(out, String(node))
    }
    if (Array.isArray(node)) {
        for (const child of node) collect(child, registry, out)
        return
    }
    if (!isReactElement(node)) {
        throw new TypeError(
            'The element walker supports only synchronous elements, strings and numbers',
        )
    }
    let type = node.type
    const props = node.props
    if (type === FRAGMENT) return collect(props.children, registry, out)
    const exotic = type as ExoticType
    if (exotic.$$typeof === MEMO) type = exotic.type
    else if (exotic.$$typeof === FORWARD_REF && exotic.render) {
        return collect(exotic.render(props, null), registry, out)
    }
    const tag = hostTagOf(type)
    if (tag !== undefined) {
        const header =
            tag === 'page' && props.header !== undefined
                ? resolveList(props.header, registry)
                : undefined
        const footer =
            tag === 'page' && props.footer !== undefined
                ? resolveList(props.footer, registry)
                : undefined
        const slots: { header?: Built[]; footer?: Built[] } = {}
        if (header) slots.header = header
        if (footer) slots.footer = footer
        const children = resolveList(props.children, registry)
        return appendBuilt(
            out,
            buildHost(tag, props, children, slots, registry),
        )
    }
    if (typeof type !== 'function') {
        throw new TypeError(
            `The element walker cannot render ${String((type as ExoticType)?.$$typeof ?? type)} (context providers, Suspense and other React types need React's renderer)`,
        )
    }
    collect((type as (p: unknown) => unknown)(props), registry, out)
}
