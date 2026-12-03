import type { BackendName, RenderInput } from '@rentnerkev/pdf'
import type { ChangeEvent, KeyboardEvent } from 'react'
import type {
    Problem,
    KeyedProblemView,
} from '../../../lib/document/Types/problems.ts'

/** An example document the playground can load into the editor. */
export interface PlaygroundExample {
    readonly id: string
    readonly title: string
    /** File name below `/examples/` (`web/playground/examples`). */
    readonly file: string
}

/** Figures of a successful render. */
export interface RenderStats {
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
 * The editor's module: `idle` before the first source, `loading` while it
 * is transpiled and imported, `ready` with its document or `failed`.
 */
export interface DocumentModuleState {
    readonly status: 'idle' | 'loading' | 'ready' | 'failed'
    /** The latest document; it stays while newer input fails. */
    readonly document?: RenderInput
    /** The source request responsible for this document and its render. */
    readonly signal?: AbortSignal
    /** Syntax errors or the error thrown while loading the latest source. */
    readonly problems: readonly Problem[]
}

/** The rendered document: the latest PDF stays visible while new input fails. */
export interface DocumentRenderState {
    readonly status: RenderStatus
    readonly problems: readonly Problem[]
    readonly stats?: RenderStats
    /** Object URL of the latest successful PDF. */
    readonly pdfUrl?: string
}

export interface DocumentRenderHandler {
    readonly handleCancel: () => void
    readonly handleSchedule: (source: string, debounceMs?: number) => void
}

export interface PlaygroundLogicResult {
    state: {
        examples: readonly PlaygroundExample[]
        exampleId: string
        source: string
        /** The example's source differs from the editor's. */
        isEdited: boolean
        render: DocumentRenderState
        renderSummary: string
        /** The render's problems as the panel shows them. */
        problems: readonly KeyedProblemView[]
        downloadName: string
    }
    handler: {
        handleSelectExample: (event: ChangeEvent<HTMLSelectElement>) => void
        handleSourceChange: (event: ChangeEvent<HTMLTextAreaElement>) => void
        handleEditorKeyDown: (event: KeyboardEvent<HTMLTextAreaElement>) => void
        handleReset: () => void
    }
}

export interface ToolbarProps {
    readonly examples: readonly PlaygroundExample[]
    readonly exampleId: string
    readonly isEdited: boolean
    readonly renderSummary: string
    readonly pdfUrl?: string
    readonly downloadName: string
    readonly onSelectExample: PlaygroundLogicResult['handler']['handleSelectExample']
    readonly onReset: () => void
}

export interface EditorProps {
    readonly source: string
    readonly onChange: PlaygroundLogicResult['handler']['handleSourceChange']
    readonly onKeyDown: PlaygroundLogicResult['handler']['handleEditorKeyDown']
}

export interface ProblemsPanelProps {
    readonly problems: readonly KeyedProblemView[]
}

export interface PreviewProps {
    readonly pdfUrl?: string
    readonly status: RenderStatus
}
