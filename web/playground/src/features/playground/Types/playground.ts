import type { RenderInput } from '@rentnerkev/pdf'
import type { ChangeEvent, KeyboardEvent } from 'react'
import type {
    Problem,
    ProblemView,
} from '../../../lib/document/Types/problems.ts'
import type { RenderStats } from '../../../lib/document/Types/render.ts'
import type { PlaygroundExample } from './examples.ts'

/** Where the current source is in the transpile and render pipeline. */
export type RenderStatus = 'loading' | 'rendering' | 'done' | 'failed'

/**
 * The editor's module: `idle` before the first source, `loading` while it
 * is transpiled and imported, `ready` with its document or `failed`.
 */
export interface DocumentModuleState {
    readonly status: 'idle' | 'loading' | 'ready' | 'failed'
    /** The latest document; it stays while newer input fails. */
    readonly document?: RenderInput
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

export interface PlaygroundLogicResult {
    state: {
        examples: readonly PlaygroundExample[]
        exampleId: string
        source: string
        /** The example's source differs from the editor's. */
        isEdited: boolean
        render: DocumentRenderState
        /** The render's problems as the panel shows them. */
        problems: readonly ProblemView[]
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
    readonly render: DocumentRenderState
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
    readonly problems: readonly ProblemView[]
}

export interface PreviewProps {
    readonly pdfUrl?: string
    readonly status: RenderStatus
}
