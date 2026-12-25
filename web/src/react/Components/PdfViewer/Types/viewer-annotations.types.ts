import type { PdfAnnotation, PdfHighlight } from '../../../../viewer/core.ts'
import type { ViewerMessage } from './viewer-language.types.ts'

/** What an app or the reader added, with a name that stays the same. */
export interface ViewerAnnotation {
    readonly id: number
    readonly annotation: PdfAnnotation
}

/** The boxes of some text and the text itself. */
export type TextMark = Pick<PdfHighlight, 'boxes' | 'text'>

/** The highlights and comments of the reader, until the document changes. */
export interface ViewerAnnotations {
    readonly state: {
        /** In the order of the pages. */
        readonly items: readonly ViewerAnnotation[]
        readonly byPage: ReadonlyMap<number, readonly ViewerAnnotation[]>
        /** Whether a click on a page places a comment. */
        readonly isPlacing: boolean
        /** The comment whose text gets the focus. A new object asks again. */
        readonly focused: { readonly id: number } | undefined
        /** Says what happened, for people who cannot see the pages. */
        readonly message: ViewerMessage | undefined
    }
    readonly handler: {
        /** Marks the selected text, or the current match of the search. */
        readonly handleHighlight: () => void
        /** Adds a comment at the selected text or at the top of the page. */
        readonly handleComment: () => void
        /** Waits for a click on a page, unless text is selected. */
        readonly handlePlacing: () => void
        readonly handleCancel: () => void
        readonly handlePlace: (pageIndex: number, x: number, y: number) => void
        readonly handleShow: (id: number) => void
        readonly handleText: (id: number, text: string) => void
        readonly handleMove: (id: number, x: number, y: number) => void
        readonly handleRemove: (id: number) => void
        /**
         * Shows the marks of a tool, such as the values of an invoice, on
         * the pages. They are neither in the list nor in the file.
         */
        readonly handleMarks: (marks: readonly ViewerAnnotation[]) => void
    }
}
