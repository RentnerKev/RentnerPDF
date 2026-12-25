// Documents the playground loads into the editor are no edits to undo.
import { describe, expect, test } from 'bun:test'
import { undo } from '@codemirror/commands'
import { ensureSyntaxTree } from '@codemirror/language'
import {
    type EditorState,
    Transaction,
    type TransactionSpec,
} from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import {
    controlCodeEditor,
    createEditorState,
} from '../../../lib/editor/editor.ts'

/** The editor on a stand-in view: CodeMirror's view needs a DOM. */
function editorOf(source: string, file: string) {
    const options = { source, file, readOnly: false, onChange: () => {} }
    let state = createEditorState(options)
    /** What the editor did to the view, in order. */
    const calls: string[] = []
    const view = {
        get state() {
            return state
        },
        dispatch: (spec: Transaction | TransactionSpec) => {
            if (!(spec instanceof Transaction) && spec.effects !== undefined) {
                calls.push('effects')
            }
            state =
                spec instanceof Transaction
                    ? spec.state
                    : state.update(spec).state
        },
        setState: (next: EditorState) => {
            calls.push('setState')
            state = next
        },
        // The top of the view, as a scroll position to return to.
        scrollSnapshot: () => {
            calls.push('scrollSnapshot')
            return EditorView.scrollIntoView(0, { y: 'start' })
        },
    }
    const editor = controlCodeEditor(view as unknown as EditorView, options)
    /** Types `text` at the end, as the user would. */
    function type(text: string) {
        view.dispatch({
            changes: { from: state.doc.length, insert: text },
            userEvent: 'input.type',
        })
    }
    return { view, editor, type, calls }
}

/** `text` with Windows line ends, as a file saved on Windows reads. */
function crlf(text: string) {
    return text.replaceAll('\n', '\r\n')
}

function parsesJsx(state: EditorState): boolean {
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

    test('a reloaded file keeps the cursor and the scroll position on its text', () => {
        const source = 'const a = 1\nconst b = 2\n'
        const { view, editor, calls } = editorOf(source, 'invoice.tsx')
        editor.setReadOnly(true)
        const b = source.indexOf('b')
        view.dispatch({ selection: { anchor: b } })
        calls.length = 0

        // Saved on disk with a line added above the cursor.
        editor.setSource(`// totals\n${source}`)
        expect(view.state.selection.main.head).toBe(b + 10)
        expect(view.state.sliceDoc(b + 10, b + 11)).toBe('b')
        expect(calls).toEqual(['scrollSnapshot', 'setState', 'effects'])
        expect(undo(view)).toBe(false)

        // Another file starts at the top.
        editor.setFile('total.tsx')
        calls.length = 0
        editor.setSource('export const total = 3\n')
        expect(view.state.selection.main.head).toBe(0)
        expect(calls).toEqual(['setState'])
    })

    test('a file saved with CRLF line ends keeps the cursor on its text', () => {
        const source = 'const a = 1\nconst b = 2\n'
        const { view, editor, calls } = editorOf(source, 'invoice.tsx')
        const b = source.indexOf('b')
        view.dispatch({ selection: { anchor: b } })
        calls.length = 0

        // The same text from disk with Windows line ends changes nothing.
        editor.setSource(crlf(source))
        expect(view.state.selection.main.head).toBe(b)
        expect(calls).toEqual([])

        // A cursor at the end stays inside the document after an edit.
        view.dispatch({ selection: { anchor: view.state.doc.length } })
        editor.setSource(crlf(`// totals\n${source}`))
        expect(view.state.doc.toString()).toBe(`// totals\n${source}`)
        expect(view.state.selection.main.head).toBe(view.state.doc.length)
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
