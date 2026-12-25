import type { Diagnostic } from '@codemirror/lint'
import type { Text } from '@codemirror/state'
import type { EditorDiagnostic, EditorReveal } from './Types/editor.types.ts'

/**
 * The document range of a location: from its column to the end of the
 * line, or the line's text without its indentation when there is no
 * column. Lines beyond the text (an older render) have none.
 */
export function locationRange(
    doc: Text,
    { line, column }: Omit<EditorReveal, 'key'>,
): { from: number; to: number } | undefined {
    if (!Number.isInteger(line) || line < 1 || line > doc.lines) {
        return undefined
    }
    const { from, to, text } = doc.line(line)
    if (column !== undefined) {
        return { from: Math.min(to, from + Math.max(column - 1, 0)), to }
    }
    const indent = text.length - text.trimStart().length
    return { from: from + indent, to }
}

/** The playground's problems as CodeMirror lint diagnostics. */
export function toDiagnostics(
    doc: Text,
    diagnostics: readonly EditorDiagnostic[],
): Diagnostic[] {
    return diagnostics.flatMap(({ severity, message, ...location }) => {
        const range = locationRange(doc, location)
        return range === undefined ? [] : [{ ...range, severity, message }]
    })
}
