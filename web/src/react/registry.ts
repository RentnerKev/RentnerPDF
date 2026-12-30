// The per-render registry of the React path (D-09): React drops bytes and
// objects on custom elements, so the components register image bytes, SVG
// markup, letterhead PDFs and table data here and write only an index into
// the markup. One registry belongs to one `renderToPdf` call and reaches the
// components through context.
import { createContext } from 'react'
import { Assets } from '../engine/assets.ts'
import { ColumnarChannel, encodeDataTable } from '../engine/channel.ts'
import { engineError } from '../engine/errors.ts'
import type {
    ChannelCells,
    ChannelRange,
    DataChannel,
    DataColumn,
} from '../engine/Types/channel.types.ts'
import type { UnknownProperties } from '../components/Types/unknown-properties.types.ts'
import type { InvoiceXmlCheck } from '../invoice/Types/generated-xml.types.ts'
import type { TableColumn } from '../ir/ir.generated.ts'
import type { PdfSource } from '../ir/Types/input.types.ts'

type AttachmentContent = Parameters<Assets['attachment']>[0]

/** What crosses into the engine next to the markup. */
interface RegisteredAssets {
    readonly assets: Uint8Array[]
    readonly channel?: DataChannel
}

/**
 * Collects the assets and table cells of one React render. Entries are keyed
 * by object identity (and SVG strings by value), so a logo used on every page
 * or a component that React renders again after it suspended registers once.
 */
export class RenderRegistry {
    readonly #assets = new Assets()
    readonly #channel = new ColumnarChannel()
    /** Cell ranges by rows array, then by column kind and key. */
    readonly #ranges = new WeakMap<object, Map<string, ChannelRange>>()
    /** Attachment buffers by content, one per occurrence in the document. */
    readonly #attachments = new Map<AttachmentContent, number[]>()
    /** Owner stacks of elements by their `debug` id (development builds). */
    readonly #stacks: (string | undefined)[] = []
    /** Unknown properties by the `debug` id of their element. */
    readonly unknown = new Map<string, UnknownProperties>()
    #finished = false

    /** How the render checks the XML of an invoice with the full rules. */
    readonly invoiceCheck: InvoiceXmlCheck
    /** Whether the PDF will be encrypted, which PDF/A forbids. */
    readonly encrypted: boolean

    /** `debugLayout` of the render or its engine, before that of the document. */
    readonly debugLayout: boolean | undefined

    /** Called whenever React renders a component of the package. */
    readonly onComponent: (() => void) | undefined

    constructor(
        validate?: InvoiceXmlCheck['validate'],
        signal?: AbortSignal,
        debugLayout?: boolean,
        encrypted = false,
        onComponent?: () => void,
    ) {
        this.invoiceCheck = { sync: false, validate, signal }
        this.debugLayout = debugLayout
        this.encrypted = encrypted
        this.onComponent = onComponent
    }

    readonly #cells: ChannelCells = {
        text: (rows, key, path) =>
            this.#range(rows, `t:${key}`, () =>
                this.#channel.text(rows, key, path),
            ),
        values: (rows, key, path) =>
            this.#range(rows, `v:${key}`, () =>
                this.#channel.values(rows, key, path),
            ),
    }

    /** The bytes of a `file()`; see `Assets`. */
    read<T>(...source: Parameters<typeof Assets.prototype.read<T>>) {
        this.#open()
        return this.#assets.read<T>(...source)
    }

    /** The asset index of a PDF file. */
    asset(source: PdfSource): number {
        this.#open()
        return this.#assets.index(source)
    }

    /** The asset index of the `src` of an image or SVG; see `Assets`. */
    picture(...source: Parameters<Assets['picture']>): number {
        this.#open()
        return this.#assets.picture(...source)
    }

    /**
     * The asset index of an attachment's content: a buffer of its own, also
     * when a node shows the same bytes. `occurrence` counts the document's
     * earlier attachments with the same content, so a document that React
     * renders again reuses its buffers.
     */
    attachment(source: AttachmentContent, occurrence: number): number {
        this.#open()
        let indices = this.#attachments.get(source)
        if (indices === undefined) {
            indices = []
            this.#attachments.set(source, indices)
        }
        let index = indices[occurrence]
        if (index === undefined) {
            index = this.#assets.attachment(source)
            indices[occurrence] = index
        }
        return index
    }

    /**
     * Writes a data table's cells to the columnar channel: the row count and
     * the columns with their cell ranges, as the IR has them.
     */
    dataTable(
        data: unknown,
        columns: readonly DataColumn[],
    ): { rows: number; columns: TableColumn[] } {
        this.#open()
        return encodeDataTable(data, columns, this.#cells, 'Table')
    }

    /** Records an element, with its owner stack if known; returns its `debug` id. */
    debugId(stack?: string): string {
        this.#stacks.push(stack)
        return String(this.#stacks.length - 1)
    }

    /** The owner stack of the element with this `debug` id. */
    stack(debug: string): string | undefined {
        return this.#stacks[Number(debug)]
    }

    /** Whether any element recorded an owner stack. */
    get hasStacks(): boolean {
        return this.#stacks.length > 0
    }

    /** Ends the render: the asset buffers, the channel's buffers last. */
    finish(): RegisteredAssets {
        this.#open()
        this.#finished = true
        const channel = this.#channel.finish((buffer) =>
            this.#assets.pushOwned(buffer),
        )
        return channel === undefined
            ? { assets: this.#assets.buffers }
            : { assets: this.#assets.buffers, channel }
    }

    #range(
        rows: readonly object[],
        key: string,
        add: () => ChannelRange,
    ): ChannelRange {
        let ranges = this.#ranges.get(rows)
        if (ranges === undefined) {
            ranges = new Map()
            this.#ranges.set(rows, ranges)
        }
        let range = ranges.get(key)
        if (range === undefined) {
            range = add()
            ranges.set(key, range)
        }
        return range
    }

    #open(): void {
        if (this.#finished) {
            throw engineError(
                'INTERNAL',
                'a RentnerPDF component rendered after its render finished',
            )
        }
    }
}

/** The registry of the render in progress; `null` outside `renderToPdf()`. */
export const RegistryContext = /*#__PURE__*/ (() => {
    const context = createContext<RenderRegistry | null>(null)
    context.displayName = 'RentnerPdfRegistry'
    return context
})()
