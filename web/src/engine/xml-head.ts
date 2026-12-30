// Tells the XML of an electronic invoice from a PDF by the first bytes, before
// one of the two readers is loaded: for the viewer and for openInvoice().

/** The bytes that decide: PDF readers find `%PDF-` within the first KiB. */
export const xmlHeadLength = 1024

/** A start tag after XML white space, but not that of an HTML page. */
const markup = /^[\t\n\r ]*<(?!!doctype[\t\n\r ]+html|html[\t\n\r />])/i

/** The XML declaration, which comes first in the file. */
const declaration = /^[\t\n\r ]*<\?xml[\t\n\r ]/

function headText(file: Uint8Array): string {
    return String.fromCharCode(...file.subarray(0, xmlHeadLength))
}

/** Whether a file, or a file that was read as text, starts like a PDF. */
export function isPdfHead(file: Uint8Array | string): boolean {
    const head =
        typeof file === 'string' ? file.slice(0, xmlHeadLength) : headText(file)
    return head.includes('%PDF-')
}

/**
 * Whether the first bytes of a file, up to `xmlHeadLength`, are XML
 * rather than a PDF: they start with markup, declare XML or name a namespace,
 * and hold no PDF header. An HTML page, such as the error page of a server,
 * stays a file that the PDF reader refuses.
 */
export function isXmlHead(head: Uint8Array): boolean {
    const bytes = headText(head)
    // A byte order mark goes, and UTF-16 keeps its ASCII between zero bytes,
    // as the reader decodes both.
    const text = bytes
        .replace(/^(?:\xef\xbb\xbf|\xfe\xff|\xff\xfe)/, '')
        .replaceAll('\0', '')
    // XML declares itself or names a namespace anywhere in the head, as
    // invoices do; HTML does neither.
    return (
        !bytes.includes('%PDF-') &&
        markup.test(text) &&
        (declaration.test(text) || text.includes('xmlns'))
    )
}
