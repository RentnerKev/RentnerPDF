// Documents the playground loads into the editor are no edits to undo.
import { describe, expect, test } from 'bun:test'
import { undo } from '@codemirror/commands'
import { ensureSyntaxTree } from '@codemirror/language'
import {
    type EditorState,
    Transaction,
    type TransactionSpec,
} from '@codemirror/state'
import type { EditorView } from '@codemirror/view'
import {
    controlCodeEditor,
    createEditorState,
} from '../src/lib/editor/editor.ts'

/** The editor on a stand-in view: CodeMirror's view needs a DOM. */
const editorOf = (source: string, file: string) => {
    const options = { source, file, readOnly: false, onChange: () => {} }
    let state = createEditorState(options)
    const view = {
        get state() {
            return state
        },
        dispatch: (spec: Transaction | TransactionSpec) => {
            state =
                spec instanceof Transaction
                    ? spec.state
                    : state.update(spec).state
        },
        setState: (next: EditorState) => {
            state = next
        },
    }
    const editor = controlCodeEditor(view as unknown as EditorView, options)
    /** Types `text` at the end, as the user would. */
    const type = (text: string) =>
        view.dispatch({
            changes: { from: state.doc.length, insert: text },
            userEvent: 'input.type',
        })
    return { view, editor, type }
}

const parsesJsx = (state: EditorState): boolean => {
    let jsx = false
    ensureSyntaxTree(state, state.doc.length, 5000)?.iterate({
        enter: ({ name }) => {
            jsx ||= name.startsWith('JSX')
        },
    })
    return jsx
}

describe('controlCodeEditor', () => {
    test('undo cannot bring back the previous document or its edits', () => {
        const { view, editor, type } = editorOf('', 'invoice.tsx')
        editor.setSource('invoice')
        expect(undo(view)).toBe(false)
        type(' edited')
        editor.setFile('report.tsx')
        editor.setSource('report')
        expect(undo(view)).toBe(false)
        expect(view.state.doc.toString()).toBe('report')
        type('!')
        expect(undo(view)).toBe(true)
        expect(view.state.doc.toString()).toBe('report')
    })

    test("a loaded document keeps the file's language and read-only state", () => {
        const { view, editor } = editorOf('<Text />', 'invoice.tsx')
        expect(parsesJsx(view.state)).toBe(true)
        editor.setFile('total.ts')
        editor.setReadOnly(true)
        editor.setSource('<Total />')
        expect(parsesJsx(view.state)).toBe(false)
        expect(view.state.readOnly).toBe(true)
    })
})
