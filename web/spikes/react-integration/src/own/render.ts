import {
    appendBuilt,
    type Built,
    buildHost,
    finishDocument,
} from '../ir/build.ts'
import { createRegistry, type RenderRegistry } from '../ir/registry.ts'
import type { IrDocument } from '../model/ir.ts'
import { hostTagOf } from '../model/host.ts'
import { isContext, type Scope, withScope } from './context.ts'
import { isElement, type PdfElement, type PdfNode } from './element.ts'

/** Result of the own runtime: IR plus the asset buffers it references. */
export interface OwnRenderResult {
    readonly ir: IrDocument
    readonly assets: Uint8Array[]
}

type Pending = Built | Promise<Built[]>

/** Chain of components that produced the current subtree (for error stacks). */
interface Owner {
    readonly element: PdfElement
    readonly parent: Owner | null
}

function frameName(element: PdfElement): string {
    const source = element.source
        ? ` (${element.source.fileName}:${element.source.lineNumber})`
        : ''
    return `\n    in ${element.type.name || 'Anonymous'}${source}`
}

/** Sets a React-like component stack (innermost first) once, at the throw site. */
function withStack(
    error: unknown,
    element: PdfElement,
    owner: Owner | null,
): unknown {
    if (typeof error === 'object' && error !== null) {
        const target = error as { componentStack?: string }
        if (target.componentStack === undefined) {
            let stack = frameName(element)
            for (let frame = owner; frame !== null; frame = frame.parent) {
                stack += frameName(frame.element)
            }
            target.componentStack = stack
        }
    }
    return error
}

function isPromise(value: unknown): value is Promise<PdfNode> {
    return (
        typeof value === 'object' &&
        value !== null &&
        typeof (value as { then?: unknown }).then === 'function'
    )
}

/** Resolves a node to built items; synchronous unless something is async. */
function resolveList(
    node: PdfNode,
    scope: Scope | null,
    owner: Owner | null,
    registry: RenderRegistry,
): Built[] | Promise<Built[]> {
    const out: Pending[] = []
    if (!collect(node, scope, owner, registry, out)) return out as Built[]
    return settle(out)
}

/** Waits for all async subtrees (already running) and flattens in order. */
async function settle(out: Pending[]): Promise<Built[]> {
    const resolved = await Promise.all(out)
    const flat: Built[] = []
    for (const [index, item] of resolved.entries()) {
        if (out[index] instanceof Promise) {
            for (const built of item as Built[]) appendBuilt(flat, built)
        } else {
            appendBuilt(flat, item as Built)
        }
    }
    return flat
}

/** Pushes resolved items into `out`; returns whether a promise was pushed. */
function collect(
    node: PdfNode,
    scope: Scope | null,
    owner: Owner | null,
    registry: RenderRegistry,
    out: Pending[],
): boolean {
    if (node === null || node === undefined || typeof node === 'boolean') {
        return false
    }
    if (typeof node === 'string') {
        appendBuilt(out, node)
        return false
    }
    if (typeof node === 'number' || typeof node === 'bigint') {
        appendBuilt(out, String(node))
        return false
    }
    if (Array.isArray(node)) {
        let pending = false
        for (const child of node as readonly PdfNode[]) {
            if (collect(child, scope, owner, registry, out)) pending = true
        }
        return pending
    }
    if (isPromise(node)) {
        out.push(
            node.then((value) => resolveList(value, scope, owner, registry)),
        )
        return true
    }
    if (!isElement(node)) {
        throw new TypeError(`Objects are not valid as a RentnerPDF child`)
    }
    const { type, props } = node
    const tag = hostTagOf(type)
    if (tag !== undefined) {
        const built = buildHostElement(node, tag, scope, owner, registry)
        if (built instanceof Promise) {
            out.push(built.then((item) => [item]))
            return true
        }
        appendBuilt(out, built)
        return false
    }
    if (isContext(type)) {
        const inner: Scope = {
            context: type,
            value: props.value,
            parent: scope,
        }
        return collect(props.children as PdfNode, inner, owner, registry, out)
    }
    let result: PdfNode | Promise<PdfNode>
    try {
        result = withScope(scope, () =>
            (type as (p: unknown) => PdfNode)(props),
        )
    } catch (error) {
        throw withStack(error, node, owner)
    }
    const self: Owner = { element: node, parent: owner }
    if (isPromise(result)) {
        out.push(
            result.then(
                (value) => resolveList(value, scope, self, registry),
                (error: unknown) => {
                    throw withStack(error, node, owner)
                },
            ),
        )
        return true
    }
    return collect(result, scope, self, registry, out)
}

function buildHostElement(
    element: PdfElement,
    tag: NonNullable<ReturnType<typeof hostTagOf>>,
    scope: Scope | null,
    owner: Owner | null,
    registry: RenderRegistry,
): Built | Promise<Built> {
    const props = element.props
    const children = resolveList(
        props.children as PdfNode,
        scope,
        owner,
        registry,
    )
    const header =
        tag === 'page' && props.header !== undefined
            ? resolveList(props.header as PdfNode, scope, owner, registry)
            : undefined
    const footer =
        tag === 'page' && props.footer !== undefined
            ? resolveList(props.footer as PdfNode, scope, owner, registry)
            : undefined
    if (
        children instanceof Promise ||
        header instanceof Promise ||
        footer instanceof Promise
    ) {
        return Promise.all([children, header, footer]).then(([c, h, f]) =>
            buildHost(tag, props, c, slots(h, f), registry),
        )
    }
    return buildHost(tag, props, children, slots(header, footer), registry)
}

function slots(
    header: Built[] | undefined,
    footer: Built[] | undefined,
): { header?: Built[]; footer?: Built[] } {
    const result: { header?: Built[]; footer?: Built[] } = {}
    if (header) result.header = header
    if (footer) result.footer = footer
    return result
}

/**
 * Evaluates a lazy element tree to the IR. Components run here, so they may
 * be `async` and may read context.
 */
export async function renderToIr(element: PdfNode): Promise<OwnRenderResult> {
    const registry = createRegistry()
    const root = await resolveList(element, null, null, registry)
    return { ir: finishDocument(root, registry), assets: registry.assets }
}
