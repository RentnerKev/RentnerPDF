/** A problem the editor marks in its text; line and column count from 1. */
export interface EditorDiagnostic {
    readonly line: number
    readonly column?: number
    readonly severity: 'error' | 'warning' | 'info'
    readonly message: string
}

/** A request to show a line in the editor; a new `key` repeats it. */
export interface EditorReveal {
    readonly line: number
    readonly column?: number
    readonly key: number
}

export interface CodeEditorOptions {
    readonly source: string
    /** The document's file name; `.ts` turns JSX off. */
    readonly file: string
    readonly readOnly: boolean
    /** Called with the new text after each edit by the user. */
    readonly onChange: (source: string) => void
}

/** The CodeMirror editor as the playground drives it. */
export interface CodeEditor {
    /**
     * Replaces the text unless it is already the editor's. The undo history
     * starts anew, so undo cannot bring back the previous text. Loading the
     * shown file again keeps the cursor and the scroll position on its text.
     */
    readonly setSource: (source: string) => void
    readonly setFile: (file: string) => void
    readonly setReadOnly: (readOnly: boolean) => void
    readonly setDiagnostics: (diagnostics: readonly EditorDiagnostic[]) => void
    /** Selects the location, scrolls it into view and focuses the editor. */
    readonly reveal: (location: Omit<EditorReveal, 'key'>) => void
    readonly destroy: () => void
}
