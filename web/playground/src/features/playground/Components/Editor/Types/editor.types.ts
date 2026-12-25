import type { RefObject } from 'react'
import type {
    EditorDiagnostic,
    EditorReveal,
} from '../../../../../lib/editor/Types/editor.types.ts'

export interface EditorProps {
    readonly source: string
    /** The document's file name, shown above the editor. */
    readonly file: string
    /** App files from disk are shown, not edited. */
    readonly readOnly: boolean
    readonly diagnostics: readonly EditorDiagnostic[]
    readonly reveal?: EditorReveal
    readonly onChange: (source: string) => void
}

export interface CodeEditorLogicResult {
    refs: {
        /** The element CodeMirror renders into. */
        container: RefObject<HTMLDivElement | null>
    }
}
