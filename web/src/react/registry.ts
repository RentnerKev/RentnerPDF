// The per-render registry of the React path (D-09): React drops bytes and
// objects on custom elements, so the components register image bytes, SVG
// markup, letterhead PDFs and table data here and write only an index into
// the markup. One registry belongs to one `renderToPdf` call and reaches the
// components through context.
import { createContext } from 'react'
import { Assets } from '../engine/assets.ts'
import {
    type ChannelCells,
    type ChannelRange,
    ColumnarChannel,
    type DataChannel,
    type DataColumn,
    encodeDataTable,
} from '../engine/channel.ts'
import { engineError } from '../engine/errors.ts'
import type { TableColumn } from '../ir/ir.generated.ts'
import type { AttachmentSource, SvgSource } from '../ir/Types/input.ts'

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
    readonly #attachments = new Map<AttachmentSource, number[]>()
    /** Owner stacks of elements by their `debug` id (development builds). */
    readonly #stacks: string[] = []
    /** Full validations of invoice XML that the render waits for. */
    readonly #validations: Promise<void>[] = []
    #finished = false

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

    /** The asset index of image bytes, SVG markup or a PDF file. */
    asset(source: SvgSource): number {
        this.#open()
        return this.#assets.index(source)
    }

    /**
     * The asset index of an attachment's content: a buffer of its own, also
     * when a node shows the same bytes. `occurrence` counts the document's
     * earlier attachments with the same content, so a document that React
     * renders again reuses its buffers.
     */
    attachment(source: AttachmentSource, occurrence: number): number {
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

    /** Records an element's owner stack; returns its `debug` id. */
    debugId(stack: string): string {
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

    /**
     * Makes the render wait for the full validation of an invoice's XML;
     * its rejection fails the render once React has finished.
     */
    validation(validation: Promise<void>): void {
        this.#open()
        // Read by `validated()`; React may fail first.
        validation.catch(() => undefined)
        this.#validations.push(validation)
    }

    /** Settles once every validation has passed, or rejects with the first failure. */
    async validated(): Promise<void> {
        await Promise.all(this.#validations)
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
