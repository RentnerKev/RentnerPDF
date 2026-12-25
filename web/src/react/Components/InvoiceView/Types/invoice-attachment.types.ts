import type { ViewerPart } from '../../PdfViewer/viewer-styles.ts'

/**
 * A file that a supporting document (BG-24) embeds. Everything here is what
 * the XML says, and as untrusted as the invoice.
 */
export interface InvoiceAttachmentFile {
    /** The Base64 text, which may hold white space. */
    readonly content: string
    /** The file name, or without one the reference of the document. */
    readonly name: string | undefined
    readonly mimeType: string | undefined
}

/** What the browser gets to save an attachment, safe to use as it is. */
export interface InvoiceSavedFile {
    readonly name: string
    readonly type: string
}

/** The action of an embedded file, which loads with the first one shown. */
export interface InvoiceAttachmentProps {
    readonly part: ViewerPart
    readonly attachment: InvoiceAttachmentFile
    /** Called when the file cannot be saved. */
    readonly onError?: (error: unknown) => void
}

export interface InvoiceAttachmentLogicResult {
    readonly state: {
        /** The name that the file is saved under. */
        readonly name: string
        /** The content turned out to be no Base64. */
        readonly isDamaged: boolean
    }
    readonly handler: {
        /** Decodes the file and saves it. */
        readonly handleDownload: () => void
    }
}
