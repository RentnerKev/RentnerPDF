import type { BackendName, RenderInput } from '@rentnerkev/pdf'
import type {
    PdfFormValues,
    PdfViewerToolbarSelectProps,
} from '@rentnerkev/pdf/viewer'
import type { Option } from '@rentnerkev/select'
import type { RefObject } from 'react'
import type { AppFileSummary } from '../../../lib/dev/Types/dev-server.types.ts'
import type {
    DocumentOrigin,
    KeyedProblemView,
    LabeledLocation,
    Problem,
} from '../../../lib/document/Types/problems.types.ts'
import type {
    EditorDiagnostic,
    EditorReveal,
} from '../../../lib/editor/Types/editor.types.ts'

/** An example document the playground can load into the editor. */
export interface PlaygroundExample {
    readonly id: string
    readonly title: string
    /** File name below `/examples/` (`web/playground/examples`). */
    readonly file: string
}

/**
 * The document in the picker: an example in the editor, or an app file the
 * development server builds from disk (`--file`).
 */
export type DocumentSelection =
    | { readonly kind: 'example'; readonly id: string }
    | { readonly kind: 'app'; readonly id: string }

/** What the playground compiles: the editor's source or an app file's build. */
export type DocumentRequest =
    | {
          readonly kind: 'source'
          readonly source: string
          /** The file name the source has, for example `invoice.tsx`. */
          readonly file: string
      }
    | { readonly kind: 'app'; readonly id: string }

/** Figures of a successful render. */
interface RenderStats {
    readonly pageCount: number
    readonly bytes: number
    /**
     * Milliseconds from handing the document to the engine until its PDF:
     * evaluation, waiting for the worker and rendering.
     */
    readonly milliseconds: number
    readonly backend: BackendName
}

/** Where the current source is in the transpile and render pipeline. */
export type RenderStatus = 'idle' | 'loading' | 'rendering' | 'done' | 'failed'

/**
 * The document's module: `idle` before the first source, `loading` while it
 * is transpiled and imported, `ready` with its document or `failed`.
 */
export interface DocumentModuleState {
    readonly status: 'idle' | 'loading' | 'ready' | 'failed'
    /** The latest document; it stays while newer input fails. */
    readonly document?: RenderInput
    /** The source request responsible for this document and its render. */
    readonly signal?: AbortSignal
    /** Where the latest document came from, to locate its render errors. */
    readonly origin?: DocumentOrigin
    /** Syntax errors or the error thrown while loading the latest source. */
    readonly problems: readonly Problem[]
    /** An app file's sources the editor can show, from its latest build. */
    readonly files?: readonly string[]
}

/** The rendered document: the latest PDF stays visible while new input fails. */
export interface DocumentRenderState {
    readonly status: RenderStatus
    readonly problems: readonly Problem[]
    /** An app file's sources the editor can show, from its latest build. */
    readonly files?: readonly string[]
    readonly stats?: RenderStats
    readonly pdf?: Uint8Array
    /** Object URL of the latest successful PDF. */
    readonly pdfUrl?: string
}

export interface DocumentRenderHandler {
    readonly handleCancel: () => void
    readonly handleSchedule: (
        request: DocumentRequest,
        debounceMs?: number,
    ) => void
}

/** A problem as the panel lists it. */
export interface PanelProblem extends KeyedProblemView {
    /** The location can be shown in the editor. */
    readonly canReveal: boolean
}

/** What the development server's connection tells the page. */
export interface DevServerState {
    /** The app files the server previews; empty without `--file`. */
    readonly appFiles: readonly AppFileSummary[]
    /** The last failed rebuild of the playground, until dismissed. */
    readonly notice?: string
}

export interface DevServerOptions {
    /** An app file was rebuilt after a change on disk. */
    readonly onAppFileChange: (id: string) => void
    /** Called before the page reloads for a rebuilt playground. */
    readonly onReload: () => void
}

export interface PlaygroundLogicResult {
    state: {
        documentOptions: readonly Option[]
        /** The picker's value: `example:<id>` or `app:<id>`. */
        documentValue: string
        browserPreview: boolean
        formValues?: PdfFormValues
        source: string
        /** The file the editor shows. */
        file: string
        readOnly: boolean
        /** The example's source differs from the editor's. */
        isEdited: boolean
        render: DocumentRenderState
        renderSummary: string
        /** The render's problems as the panel shows them. */
        problems: readonly PanelProblem[]
        /** The problems located in the editor's file. */
        diagnostics: readonly EditorDiagnostic[]
        reveal?: EditorReveal
        notice?: string
        downloadName: string
    }
    handler: {
        handleSelectDocument: (value: string) => void
        handleSelectPreview: (value: string) => void
        handleFormChange: (values: PdfFormValues) => void
        handleSourceChange: (source: string) => void
        handleReset: () => void
        handleReveal: (location: LabeledLocation) => void
        handleDismissNotice: () => void
    }
}

export interface ToolbarSelectProps extends Omit<
    PdfViewerToolbarSelectProps,
    'part'
> {
    readonly part?: PdfViewerToolbarSelectProps['part']
    readonly className?: string
}

export interface ToolbarSelectLogicResult {
    state: {
        container: HTMLDivElement | null
        compact: boolean
        tooltip: string
        tooltipOpen: boolean
    }
    refs: { trigger: RefObject<HTMLButtonElement | null> }
    handler: { handleTooltipOpen: (open: boolean) => void }
    setter: { setContainer: (container: HTMLDivElement | null) => void }
}

export interface ToolbarProps {
    readonly documentOptions: readonly Option[]
    readonly documentValue: string
    readonly isEdited: boolean
    readonly renderSummary: string
    readonly status: RenderStatus
    readonly pdfUrl?: string
    readonly downloadName: string
    readonly onSelectDocument: PlaygroundLogicResult['handler']['handleSelectDocument']
    readonly browserPreview: boolean
    readonly onSelectPreview: PlaygroundLogicResult['handler']['handleSelectPreview']
    readonly onReset: () => void
}

export interface ProblemsPanelProps {
    readonly problems: readonly PanelProblem[]
    readonly notice?: string
    readonly onReveal: (location: LabeledLocation) => void
    readonly onDismissNotice: () => void
}

export interface PreviewProps {
    readonly formValues?: PdfFormValues
    readonly downloadName: string
    readonly onFormChange: PlaygroundLogicResult['handler']['handleFormChange']
    readonly pdf?: Uint8Array
    readonly browserPreview: boolean
    readonly pdfUrl?: string
    readonly status: RenderStatus
}
