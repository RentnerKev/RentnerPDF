import type { ButtonHTMLAttributes, ReactNode } from 'react'
import type { RenderInput } from '../../../../engine/Types/engine.types.ts'
import type { PdfRendererSource } from '../../../Types/preview.types.ts'

export interface PdfDownloadProps extends Omit<
    ButtonHTMLAttributes<HTMLButtonElement>,
    'type'
> {
    /** What to download; without a document the button is disabled. */
    readonly document: RenderInput | null | undefined
    /** The name of the file, such as `invoice.pdf`. Defaults to `document.pdf`. */
    readonly fileName?: string | undefined
    /**
     * What renders the document. Without it, all documents of the page share
     * one engine in a Web Worker, as with `usePdf`.
     */
    readonly engine?: PdfRendererSource | undefined
    /**
     * Shown in the button while the PDF renders. Defaults to its usual
     * content.
     */
    readonly fallback?: ReactNode
    /**
     * Shown after the button when the PDF could not be rendered, until the
     * next click tries again: a node, or a function of the error. Without it,
     * the error goes to the console.
     */
    readonly error?: ReactNode | ((error: unknown) => ReactNode)
}

/** The button of the component, which a server renders as well. */
export interface PdfDownloadButtonProps extends PdfDownloadProps {
    readonly isRendering?: boolean
}

export type PdfDownloadState =
    | { readonly status: 'idle' | 'rendering' }
    | { readonly status: 'failed'; readonly error: unknown }
