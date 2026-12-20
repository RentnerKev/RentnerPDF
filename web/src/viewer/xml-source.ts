// Tells the XML of an electronic invoice from a PDF by the first bytes of a
// viewer source, before the viewer loads either reader.

/** The bytes that decide: PDF readers find `%PDF-` within the first KiB. */
export const xmlHeadLength = 1024

/** A start tag after XML white space, but not that of an HTML page. */
const markup = /^[\t\n\r ]*<(?!!doctype[\t\n\r ]+html|html[\t\n\r />])/i

/** XML declares itself or names a namespace, as invoices do; HTML neither. */
const declared = /^[\t\n\r ]*<\?xml[\t\n\r ]|xmlns/

/**
 * Whether the first bytes of a viewer source, up to `xmlHeadLength`, are XML
 * rather than a PDF: they start with markup, declare XML or name a namespace,
 * and hold no PDF header. An HTML page, such as the error page of a server,
 * stays a file that the PDF reader refuses.
 */
export function isXmlHead(head: Uint8Array): boolean {
    const bytes = String.fromCharCode(...head.subarray(0, xmlHeadLength))
    // A byte order mark goes, and UTF-16 keeps its ASCII between zero bytes,
    // as the reader decodes both.
    const text = bytes
        .replace(/^(?:\xef\xbb\xbf|\xfe\xff|\xff\xfe)/, '')
        .replaceAll('\0', '')
    return !bytes.includes('%PDF-') && markup.test(text) && declared.test(text)
}

/** Whether a file of a viewer source is XML, by `isXmlHead()`. */
export const isXmlSource = async (file: Blob): Promise<boolean> =>
    isXmlHead(new Uint8Array(await file.slice(0, xmlHeadLength).arrayBuffer()))
