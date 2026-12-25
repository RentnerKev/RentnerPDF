import { useLayoutEffect, useRef, useState } from 'react'
import type { InvoiceTableLogicResult } from '../Types/invoice-view.types.ts'

interface TableFrame {
    readonly scrollWidth: number
    readonly clientWidth: number
    readonly firstElementChild: TableFrame
}

// The package also typechecks without the DOM library.
const browser = globalThis as unknown as {
    readonly ResizeObserver?: new (onResize: () => void) => {
        observe(element: TableFrame): void
        disconnect(): void
    }
}

/**
 * Whether a table is wider than its frame, which then scrolls. Other tables
 * stay out of the order in which the keyboard goes through the invoice.
 */
export function useInvoiceTableLogic(): InvoiceTableLogicResult {
    const frame = useRef<HTMLDivElement>(null)
    const [isScrollable, setScrollable] = useState(false)

    useLayoutEffect(() => {
        const element = frame.current as unknown as TableFrame | null
        if (element === null || browser.ResizeObserver === undefined) return
        const observer = new browser.ResizeObserver(() =>
            setScrollable(element.scrollWidth > element.clientWidth),
        )
        observer.observe(element)
        // Its content changes the table, such as with the original values.
        observer.observe(element.firstElementChild)
        return () => observer.disconnect()
    }, [])

    return { state: { isScrollable }, refs: { frame } }
}
