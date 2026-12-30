// Evaluates lazy JSX elements to the IR. Components run here, inside
// `render()`, so they may be `async` and may read context. Evaluation stays
// synchronous until a component returns a promise; async siblings then run
// concurrently and their results keep document order. An aborted signal
// stops the traversal before the next component runs, and the evaluation
// rejects with `ABORTED` at once instead of waiting for pending components.
import { hostName } from '../components/host.ts'
import { hasOwnText } from '../components/list.ts'
import { InvoiceCheckContext } from '../components/invoice-check-context.ts'
import { REACT_COMPONENT } from '../components/react-component.ts'
import type { HostName } from '../components/Types/host.types.ts'
import type { TextAttributes } from '../components/Types/props.types.ts'
import { raceAbort, throwIfAborted } from '../engine/abort.ts'
import type { RenderOptions } from '../engine/Types/render-options.types.ts'
import type { InvoiceXmlCheck } from '../invoice/Types/generated-xml.types.ts'
import { cell, text } from '../ir/factories.ts'
import { pageVariantNames } from '../ir/page-variants.ts'
import type { DocumentInput } from '../ir/Types/input.types.ts'
import { isContext, runInScope } from './context.ts'
import { Fragment, isElement } from './element.ts'
import {
    componentName,
    describe,
    describeItem,
    invalid,
    withFrame,
    withFrameAsync,
} from './evaluate-errors.ts'
import {
    build,
    buildInline,
    emptyNodes,
    isBlank,
    isContent,
    recordSource,
} from './evaluate-nodes.ts'
import { sourceOf } from './source.ts'
import type { Scope } from './Types/context.types.ts'
import type { PdfElement, SourceLocation } from './Types/element.types.ts'
import type {
    CustomCellItems,
    Evaluated,
    Evaluation,
    Item,
    RegionItems,
} from './Types/evaluate.types.ts'

type Items = Item[] | Promise<Item[]>

function ignore(): void {
    return undefined
}
const evaluationCheckpoint = Promise.resolve()

function abandon(parts: readonly Items[] | undefined): void {
    for (const part of parts ?? []) {
        if (part instanceof Promise) void part.catch(ignore)
    }
}

function settleParts(parts: Items[], tail: Item[]): Promise<Item[]> {
    parts.push(tail)
    // eslint-disable-next-line @typescript-eslint/await-thenable -- synchronous parts keep their place in document order
    return Promise.all(parts).then((settled) => settled.flat())
}

function childrenOf(element: PdfElement): unknown {
    return (element.props as { children?: unknown }).children
}

function isList(value: unknown): value is readonly unknown[] {
    return Array.isArray(value)
}

const noItems: Item[] = []

function isEmpty(value: unknown): boolean {
    return value === null || value === undefined || typeof value === 'boolean'
}

function singleItem(item: Item, out?: Item[]): Item[] {
    if (out === undefined) return [item]
    out.push(item)
    return noItems
}

function evaluateNode(
    node: unknown,
    scope: Scope | null,
    evaluation: Evaluation,
    inText = false,
): Items {
    if (!isList(node)) return evaluateSingle(node, scope, evaluation, inText)
    const items: Item[] = []
    const parts = collect(node, scope, evaluation, inText, items)
    return parts === undefined ? items : settleParts(parts, items)
}

function collect(
    node: unknown,
    scope: Scope | null,
    evaluation: Evaluation,
    inText: boolean,
    out: Item[],
    parts?: Items[],
): Items[] | undefined {
    if (isList(node)) {
        try {
            for (const child of node) {
                parts = collect(child, scope, evaluation, inText, out, parts)
            }
            return parts
        } catch (error) {
            abandon(parts)
            throw error
        }
    }
    const items = evaluateSingle(node, scope, evaluation, inText, out)
    if (items instanceof Promise) {
        parts ??= []
        parts.push(out.splice(0), items)
    } else {
        for (const item of items) out.push(item)
    }
    return parts
}

function evaluateSingle(
    node: unknown,
    scope: Scope | null,
    evaluation: Evaluation,
    inText: boolean,
    out?: Item[],
): Items {
    if (isEmpty(node)) return noItems
    if (typeof node === 'string')
        return singleItem({ kind: 'text', value: node }, out)
    if (typeof node === 'number' || typeof node === 'bigint') {
        return singleItem({ kind: 'text', value: String(node) }, out)
    }
    if (node instanceof Promise) {
        if (evaluation.sync) {
            void node.catch(ignore)
            throw invalid(
                'renderSync() cannot wait for a promise child; use render() instead',
                undefined,
            )
        }
        return node.then((value: unknown) =>
            evaluateNode(value, scope, evaluation, inText),
        )
    }
    if (isElement(node))
        return evaluateElement(node, scope, evaluation, inText, out)
    throw invalid(
        typeof node === 'function'
            ? `Functions are not valid children; render ${describe(node)} as an element instead`
            : `Expected an element, a string or a number as a child, found ${describe(node)}`,
        undefined,
    )
}

function evaluateElement(
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
    inText: boolean,
    out?: Item[],
): Items {
    const { type } = element
    const name = hostName(type)
    if (name === undefined) {
        const context = type !== Fragment && isContext(type) ? type : undefined
        if (type === Fragment || context !== undefined) {
            const inner =
                context === undefined
                    ? scope
                    : {
                          context,
                          value: (element.props as { value?: unknown }).value,
                          parent: scope,
                      }
            const children = childrenOf(element)
            if (out === undefined)
                return evaluateNode(children, inner, evaluation, inText)
            const parts = collect(children, inner, evaluation, inText, out)
            return parts === undefined
                ? noItems
                : settleParts(parts, out.splice(0))
        }
    }
    try {
        if (name !== undefined) {
            const item = buildHost(name, element, scope, evaluation, inText)
            return item instanceof Promise
                ? withFrameAsync(
                      item.then((built) => [built]),
                      element,
                  )
                : singleItem(item, out)
        }
        if (typeof type !== 'function') {
            throw invalid(
                `Element types are components; found ${describe(type)}`,
                sourceOf(element),
            )
        }
        if (REACT_COMPONENT in type) {
            throw invalid(
                `<${componentName(type)}> from @rentnerkev/pdf/react renders only with renderToPdf(); with the own JSX runtime, import the components from @rentnerkev/pdf`,
                sourceOf(element),
            )
        }
        // Traversal stops before the next component runs.
        throwIfAborted(evaluation.signal)
        // JSX and jsx() type-checked the props against the component.
        const result: unknown = runInScope(scope, () =>
            type(element.props as never),
        )
        if (result instanceof Promise) {
            if (evaluation.sync) {
                void result.catch(ignore)
                throw invalid(
                    `renderSync() cannot render the async component <${componentName(type)}>; use render() instead`,
                    sourceOf(element),
                )
            }
            return withFrameAsync(
                result.then((value: unknown) =>
                    evaluateNode(value, scope, evaluation, inText),
                ),
                element,
            )
        }
        const items = evaluateNode(result, scope, evaluation, inText)
        return items instanceof Promise ? withFrameAsync(items, element) : items
    } catch (error) {
        throw withFrame(error, element)
    }
}

function leafText(value: unknown): string | undefined {
    return isEmpty(value)
        ? ''
        : typeof value === 'string'
          ? value
          : typeof value === 'number' || typeof value === 'bigint'
            ? String(value)
            : undefined
}

function buildHost(
    name: HostName,
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
    inText: boolean,
): Item | Promise<Item> {
    const raw = childrenOf(element)
    const inline = inText && (name === 'Text' || name === 'Link')
    if (!inline && (name === 'Text' || name === 'Cell')) {
        const primitive = leafText(raw)
        if (primitive !== undefined) {
            const value =
                name === 'Text'
                    ? text(element.props as TextAttributes, primitive)
                    : cell(
                          element.props,
                          isBlank(primitive) ? emptyNodes : primitive,
                      )
            recordSource(element, value, evaluation)
            return {
                kind: name === 'Text' ? 'node' : 'cell',
                value,
                element,
            } as Item
        }
    }
    const children = isEmpty(raw)
        ? noItems
        : evaluateNode(
              raw,
              scope,
              evaluation,
              inline ||
                  name === 'Text' ||
                  (name === 'ListItem' && hasOwnText(raw, Fragment)),
          )
    if (inline) {
        return children instanceof Promise
            ? children.then((items) =>
                  buildInline(name, element, items, evaluation),
              )
            : buildInline(name, element, children, evaluation)
    }
    let regions: RegionItems | Promise<RegionItems> | undefined
    let cells: CustomCellItems | Promise<CustomCellItems> | undefined
    try {
        if (name === 'Page') {
            regions = evaluateRegions(element, scope, evaluation)
        } else if (name === 'Table') {
            cells = evaluateCustomCells(element, scope, evaluation)
        }
    } catch (error) {
        // Pending children must not reject unobserved.
        if (children instanceof Promise) void children.catch(ignore)
        throw error
    }
    if (
        children instanceof Promise ||
        regions instanceof Promise ||
        cells instanceof Promise
    ) {
        return Promise.all([children, regions, cells]).then(
            ([items, evaluatedRegions, evaluatedCells]) =>
                build(
                    name,
                    element,
                    items,
                    evaluation,
                    evaluatedRegions,
                    evaluatedCells,
                ),
        )
    }
    return build(name, element, children, evaluation, regions, cells)
}

/**
 * Calls the `cell` of a data table's columns for every row and evaluates
 * what it returns like children; `undefined` without such columns.
 */
function evaluateCustomCells(
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
): CustomCellItems | Promise<CustomCellItems> | undefined {
    const { data, columns } = element.props as {
        data?: unknown
        columns?: unknown
    }
    // Without arrays, the encoder reports `data` and `columns`.
    if (!isList(data) || !isList(columns)) return undefined
    const result = new Map<number, Item[][]>()
    const pending: Promise<unknown>[] = []
    try {
        for (const [column, input] of columns.entries()) {
            const render: unknown =
                typeof input === 'object' && input !== null
                    ? (input as { cell?: unknown }).cell
                    : undefined
            if (typeof render !== 'function') continue
            const rows: Item[][] = []
            result.set(column, rows)
            for (const [index, item] of data.entries()) {
                // Renderers are user code like components: none runs after an abort.
                throwIfAborted(evaluation.signal)
                const value: unknown = runInScope(scope, () =>
                    (render as (row: unknown, rowIndex: number) => unknown)(
                        item,
                        index,
                    ),
                )
                const items = evaluateNode(value, scope, evaluation)
                if (items instanceof Promise) {
                    pending.push(
                        items.then((settled) => (rows[index] = settled)),
                    )
                } else {
                    rows[index] = items
                }
            }
        }
    } catch (error) {
        // Cells evaluated before must not reject unobserved.
        for (const part of pending) void part.catch(ignore)
        throw error
    }
    if (result.size === 0) return undefined
    return pending.length === 0
        ? result
        : Promise.all(pending).then(() => result)
}

/**
 * Evaluates a page's `header` and `footer` props and those of its
 * variants, which are elements like children.
 */
function evaluateRegions(
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
): RegionItems | Promise<RegionItems> {
    const pending: Promise<void>[] = []
    function evaluateProp(
        value: unknown,
        store: (items: Item[]) => void,
    ): void {
        let items: Items
        try {
            items = evaluateNode(value, scope, evaluation)
        } catch (error) {
            // Regions evaluated before must not reject unobserved.
            for (const part of pending) void part.catch(ignore)
            throw error
        }
        if (items instanceof Promise) pending.push(items.then(store))
        else store(items)
    }
    const result: {
        header?: Item[]
        footer?: Item[]
        variants: Record<
            string,
            { header?: Item[] | null; footer?: Item[] | null }
        >
    } = { variants: {} }
    const props = element.props as Record<string, unknown>
    const { header, footer } = props
    if (header !== undefined && header !== null) {
        evaluateProp(header, (items) => (result.header = items))
    }
    if (footer !== undefined && footer !== null) {
        evaluateProp(footer, (items) => (result.footer = items))
    }
    for (const key of pageVariantNames) {
        const variant: unknown = props[key]
        if (typeof variant !== 'object' || variant === null) continue
        const evaluated: { header?: Item[] | null; footer?: Item[] | null } = {}
        result.variants[key] = evaluated
        for (const slot of ['header', 'footer'] as const) {
            const value: unknown = (
                variant as { header?: unknown; footer?: unknown }
            )[slot]
            if (value === null) evaluated[slot] = null
            else if (value !== undefined) {
                evaluateProp(value, (items) => (evaluated[slot] = items))
            }
        }
    }
    return pending.length === 0
        ? result
        : Promise.all(pending).then(() => result)
}

const pathSegment = /[^.[\]]+/g

/** Finds the JSX source of the deepest element along an IR path. */
function locate(
    root: DocumentInput,
    path: string,
    elements: WeakMap<object, PdfElement>,
): SourceLocation | undefined {
    let current: unknown = root
    let found = elements.get(root)
    for (const [segment] of path.matchAll(pathSegment)) {
        if (typeof current !== 'object' || current === null) break
        current = (current as Record<string, unknown>)[segment]
        if (typeof current === 'object' && current !== null) {
            found = elements.get(current) ?? found
        }
    }
    return found === undefined ? undefined : sourceOf(found)
}

function finish(items: readonly Item[], evaluation: Evaluation): Evaluated {
    const rendered = items.filter(isContent)
    const [root] = rendered
    if (rendered.length !== 1 || root?.kind !== 'document') {
        const found =
            rendered.length === 0
                ? 'it rendered nothing'
                : `found ${rendered.slice(0, 3).map(describeItem).join(', ')}`
        const source =
            root === undefined || root.kind === 'text'
                ? undefined
                : sourceOf(root.element)
        throw invalid(
            `The root element must render one <Document>; ${found}`,
            source,
        )
    }
    const { elements } = evaluation
    return elements === undefined
        ? { document: root.value }
        : {
              document: root.value,
              locate: (path) => locate(root.value, path, elements),
          }
}

/**
 * The scope that tells documents with `eInvoice` how to check their XML.
 * Callers of `evaluate()` pass it, so that only their bundles contain it.
 */
export function invoiceScope(check: InvoiceXmlCheck): Scope {
    return {
        context: InvoiceCheckContext as Scope['context'],
        value: check,
        parent: null,
    }
}

/**
 * Evaluates an element tree; components may be `async`. When `signal`
 * aborts, no further component runs and the promise rejects with `ABORTED`
 * at once; components already running are not interrupted, and what they
 * return is discarded. The tree is in `scope` from its start, such as an
 * `invoiceScope()`; without one, a document with `eInvoice` validates its
 * XML on this thread.
 */
export async function evaluate(
    element: PdfElement,
    signal?: AbortSignal,
    scope: Scope | null = null,
): Promise<Evaluated> {
    throwIfAborted(signal)
    const evaluation: Evaluation = { sync: false, elements: undefined, signal }
    let items = evaluateNode(element, scope, evaluation)
    if (items instanceof Promise) items = await raceAbort(items, signal)
    else if (signal) {
        // The caller can still abort immediately after starting a synchronous tree.
        await evaluationCheckpoint
        throwIfAborted(signal)
    }
    return finish(items, evaluation)
}

/**
 * Evaluates an element tree synchronously; async components are errors. A
 * document with `eInvoice` validates its XML only with a module that is
 * loaded or loads at once.
 */
export function evaluateSync(element: PdfElement): Evaluated {
    const evaluation: Evaluation = {
        sync: true,
        elements: undefined,
        signal: undefined,
    }
    const items = evaluateNode(
        element,
        invoiceScope({ sync: true }),
        evaluation,
    )
    if (items instanceof Promise) {
        void items.catch(ignore)
        throw invalid(
            'renderSync() cannot render async components; use render() instead',
            sourceOf(element),
        )
    }
    return finish(items, evaluation)
}

/**
 * Evaluates a JSX element tree to the IR document the engine renders, for
 * logging, snapshots or caching. Components may be `async`. Image and SVG
 * nodes carry their content in `src`; the engine sends it next to the JSON.
 * `signal` stops the evaluation like a render's: no further component runs
 * and the promise rejects with `ABORTED`.
 */
export async function renderToIr(
    element: PdfElement,
    options?: RenderOptions,
): Promise<DocumentInput> {
    return (await evaluate(element, options?.signal)).document
}

/** Like {@link renderToIr}, for synchronous component trees. */
export function renderToIrSync(element: PdfElement): DocumentInput {
    return evaluateSync(element).document
}
