import type { PdfSource } from '../../../viewer/core.ts'

interface DownloadLink {
    href: string
    download: string
    click(): void
    remove(): void
}

interface PrintFrame {
    src: string
    title: string
    style: { cssText: string }
    addEventListener(
        name: 'load' | 'error',
        handler: () => void,
        options: { once: true },
    ): void
    removeEventListener(name: 'load' | 'error', handler: () => void): void
    readonly contentWindow: {
        focus(): void
        print(): void
        addEventListener?: (
            name: string,
            handler: () => void,
            options: { once: true },
        ) => void
        removeEventListener?: (name: string, handler: () => void) => void
    } | null
    remove(): void
}

const browser = globalThis as unknown as {
    document: {
        createElement(tag: 'a'): DownloadLink
        createElement(tag: 'iframe'): PrintFrame
        body: { appendChild(child: PrintFrame | DownloadLink): void }
    }
}

/** A name that every system can save a file under. */
export function safeFileName(name: string): string {
    return name.replace(/[\\/:*?"<>|\p{Cc}]/gu, '_').trim()
}

/** The name to save a source under, with the extension of its kind. */
export function downloadName(
    source: PdfSource | undefined,
    fileName?: string,
    extension: '.pdf' | '.xml' = '.pdf',
): string {
    function hasExtension(file: string) {
        return file.toLowerCase().endsWith(extension)
    }
    let name = fileName?.trim()
    if (
        !name &&
        source !== undefined &&
        typeof source !== 'string' &&
        'name' in source &&
        typeof source.name === 'string'
    )
        name = source.name
    if (
        !name &&
        source !== undefined &&
        (typeof source === 'string' || 'href' in source)
    ) {
        const url = typeof source === 'string' ? source : source.href
        try {
            const last = decodeURIComponent(
                new URL(url, 'https://localhost/').pathname.split('/').pop() ??
                    '',
            )
            if (hasExtension(last)) name = last
        } catch {
            /* Fall back to the default for an invalid percent escape. */
        }
    }
    const clean = safeFileName(name ?? '') || 'document'
    return hasExtension(clean) ? clean : clean + extension
}

export function downloadBlob(blob: Blob, name: string): void {
    const link = browser.document.createElement('a')
    const url = URL.createObjectURL(blob)
    try {
        link.href = url
        link.download = name
        browser.document.body.appendChild(link)
        link.click()
    } finally {
        link.remove()
        // Let browsers finish resolving the download after the click.
        setTimeout(() => URL.revokeObjectURL(url), 1000)
    }
}

// Print the complete PDF via the browser, including pages outside the virtual
// viewport. A display:none frame can have an empty print document.
export function printPdf(
    blob: Blob,
    signal: AbortSignal,
    onError: (error: unknown) => void,
    title: string,
): void {
    if (signal.aborted) return
    const frame = browser.document.createElement('iframe')
    const url = URL.createObjectURL(blob)
    frame.title = title
    frame.style.cssText =
        'position:fixed;inset:0;width:1px;height:1px;opacity:0;border:0;pointer-events:none'
    let disposed = false
    function dispose() {
        if (disposed) return
        disposed = true
        clearTimeout(timeout)
        signal.removeEventListener('abort', dispose)
        frame.removeEventListener('load', print)
        frame.removeEventListener('error', failed)
        try {
            frame.contentWindow?.removeEventListener?.('afterprint', dispose)
        } catch {
            // Detached or cross-origin frame windows throw on access.
        }
        frame.remove()
        URL.revokeObjectURL(url)
    }
    const timeout = setTimeout(dispose, 60_000)
    signal.addEventListener('abort', dispose, { once: true })
    function failed() {
        dispose()
        onError(new Error('Could not load the PDF for printing'))
    }
    function print() {
        try {
            const target = frame.contentWindow
            if (!target) throw new Error('PDF printing is unavailable')
            target.addEventListener?.('afterprint', dispose, { once: true })
            target.focus()
            target.print()
        } catch (error) {
            dispose()
            onError(error)
        }
    }
    try {
        frame.addEventListener('load', print, { once: true })
        frame.addEventListener('error', failed, { once: true })
        frame.src = url
        browser.document.body.appendChild(frame)
    } catch (error) {
        dispose()
        throw error
    }
}
