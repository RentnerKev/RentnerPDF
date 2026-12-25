// The files that an invoice embeds, as the tab saves them. Their names, types
// and contents come from an untrusted file, and the tab never opens them.
import { safeFileName } from '../PdfViewer/viewer-files.ts'
import type {
    InvoiceAttachmentFile,
    InvoiceSavedFile,
} from './Types/invoice-attachment.types.ts'

/**
 * The MIME types that EN 16931 allows for an attachment (BR-CL-24), as the
 * validation lists them, with the extensions of their files.
 */
const extensions: ReadonlyMap<string, readonly [string, ...string[]]> = new Map(
    [
        ['application/pdf', ['.pdf']],
        ['image/png', ['.png']],
        ['image/jpeg', ['.jpg', '.jpeg']],
        ['text/csv', ['.csv']],
        [
            'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
            ['.xlsx'],
        ],
        ['application/vnd.oasis.opendocument.spreadsheet', ['.ods']],
    ],
)

/** File systems take 255 bytes, and browsers add a number to a name. */
const maxNameBytes = 200

/** The devices of Windows, which no extension turns into a file name. */
const deviceName =
    /^(?:con|prn|aux|nul|com[\d¹²³]|lpt[\d¹²³]|conin\$|conout\$)\s*(?:\.|$)/i

/** Without the dots and spaces that hide a file or that Windows drops. */
function trimmed(name: string): string {
    return name.replace(/^[\s.]+|(?<![\s.])[\s.]+$/g, '')
}

/**
 * The name and type to save an attachment with. The name is a single path
 * component that every system accepts and that shows what it is, without
 * control or bidirectional characters. A type that EN 16931 allows adds its
 * extension to a name with another one or without any; another type is that
 * of any binary file. A file whose name leaves nothing is called `unnamed`.
 */
export function savedFile(
    { name = '', mimeType = '' }: InvoiceAttachmentFile,
    unnamed: string,
): InvoiceSavedFile {
    const type = mimeType.toLowerCase()
    const known = extensions.get(type)
    const clean = trimmed(
        safeFileName(
            name.replace(/\p{Bidi_Control}/gu, '').replace(/\s+/g, ' '),
        ),
    )
    const own = /\.[^.]{1,20}$/.exec(clean)?.[0] ?? ''
    const isKept = known === undefined || known.includes(own.toLowerCase())
    const extension = isKept ? own : known[0]
    const stem = isKept ? clean.slice(0, clean.length - own.length) : clean
    // Shortens the name before the extension and never within a character.
    const encoder = new TextEncoder()
    const { read } = encoder.encodeInto(
        stem,
        new Uint8Array(maxNameBytes - encoder.encode(extension).length),
    )
    const file = (trimmed(stem.slice(0, read)) || unnamed) + extension
    return {
        name: deviceName.test(file) ? `_${file}` : file,
        type: known ? type : 'application/octet-stream',
    }
}

/**
 * The bytes of Base64 text, or undefined for other text. As in the schema of
 * the invoice, white space may stand anywhere, and the padding is required:
 * without it, the end of the file may be missing.
 */
export function attachmentBytes(
    content: string,
): Uint8Array<ArrayBuffer> | undefined {
    const text = content.replace(/[\t\n\r ]+/g, '')
    if (text.length % 4 !== 0) return undefined
    let binary: string
    try {
        binary = atob(text)
    } catch {
        return undefined
    }
    const bytes = new Uint8Array(binary.length)
    for (let index = 0; index < bytes.length; index++)
        bytes[index] = binary.charCodeAt(index)
    return bytes
}
