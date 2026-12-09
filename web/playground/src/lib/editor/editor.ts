import {
    autocompletion,
    closeBrackets,
    closeBracketsKeymap,
    completionKeymap,
} from '@codemirror/autocomplete'
import {
    defaultKeymap,
    history,
    historyKeymap,
    indentWithTab,
} from '@codemirror/commands'
import { javascript } from '@codemirror/lang-javascript'
import {
    bracketMatching,
    foldGutter,
    foldKeymap,
    indentOnInput,
    indentUnit,
    syntaxHighlighting,
} from '@codemirror/language'
import { lintGutter, lintKeymap, setDiagnostics } from '@codemirror/lint'
import { highlightSelectionMatches, searchKeymap } from '@codemirror/search'
import { Compartment, EditorSelection, EditorState } from '@codemirror/state'
import {
    drawSelection,
    EditorView,
    highlightActiveLine,
    highlightActiveLineGutter,
    highlightSpecialChars,
    keymap,
    lineNumbers,
} from '@codemirror/view'
import { classHighlighter } from '@lezer/highlight'
import { packageCompletions } from './completions.ts'
import { locationRange, toDiagnostics } from './diagnostics.ts'
import type { CodeEditor, CodeEditorOptions } from './Types/editor.ts'

// The playground's code editor: CodeMirror with TypeScript and JSX
// highlighting, folding, bracket handling, search, completion of the
// package's exports and the render's problems as lint markers. Tab indents;
// Escape, then Tab moves the focus on (CodeMirror's tab focus mode).

const languageFor = (file: string) =>
    javascript({ typescript: true, jsx: !file.endsWith('.ts') })

const readOnlyFor = (readOnly: boolean) => [
    EditorState.readOnly.of(readOnly),
    EditorView.contentAttributes.of({ 'aria-readonly': String(readOnly) }),
]

// Colours come from CSS variables in styles.css, so the editor follows the
// page's light and dark scheme; syntax tokens get classHighlighter's
// `tok-*` classes, coloured there too.
const theme = EditorView.theme({
    '&': {
        height: '100%',
        color: 'var(--editor-text)',
        backgroundColor: 'var(--editor-background)',
        fontSize: '13px',
    },
    '&.cm-focused': { outline: 'none' },
    '.cm-scroller': {
        fontFamily: 'var(--font-mono)',
        lineHeight: '1.25rem',
    },
    '.cm-content': { caretColor: 'var(--editor-text)' },
    '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--editor-text)' },
    '.cm-gutters': {
        color: 'var(--editor-muted)',
        backgroundColor: 'var(--editor-gutter)',
        borderRight: '1px solid var(--editor-border)',
    },
    '.cm-activeLine': { backgroundColor: 'var(--editor-active-line)' },
    '.cm-activeLineGutter': { backgroundColor: 'var(--editor-active-line)' },
    '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection':
        { backgroundColor: 'var(--editor-selection)' },
    '.cm-tooltip': {
        color: 'var(--editor-text)',
        backgroundColor: 'var(--editor-gutter)',
        border: '1px solid var(--editor-border)',
    },
    '.cm-tooltip-autocomplete > ul > li[aria-selected]': {
        color: 'var(--editor-text)',
        backgroundColor: 'var(--editor-selection)',
    },
    '.cm-panels': {
        color: 'var(--editor-text)',
        backgroundColor: 'var(--editor-gutter)',
    },
})

/** The parts of the editor's configuration that change in place. */
const language = new Compartment()
const editable = new Compartment()

/** The editor's state for `source`; each loaded document gets a new one. */
export function createEditorState({
    source,
    file,
    readOnly,
    onChange,
}: CodeEditorOptions): EditorState {
    return EditorState.create({
        doc: source,
        extensions: [
            lineNumbers(),
            foldGutter(),
            lintGutter(),
            highlightSpecialChars(),
            history(),
            drawSelection(),
            indentOnInput(),
            indentUnit.of('    '),
            EditorState.tabSize.of(4),
            bracketMatching(),
            closeBrackets(),
            autocompletion({ activateOnTypingDelay: 150 }),
            EditorState.languageData.of(() => [
                { autocomplete: packageCompletions },
            ]),
            highlightActiveLine(),
            highlightActiveLineGutter(),
            highlightSelectionMatches(),
            syntaxHighlighting(classHighlighter),
            language.of(languageFor(file)),
            editable.of(readOnlyFor(readOnly)),
            EditorView.contentAttributes.of({
                'aria-label': 'Document source',
            }),
            keymap.of([
                ...closeBracketsKeymap,
                ...defaultKeymap,
                ...searchKeymap,
                ...historyKeymap,
                ...foldKeymap,
                ...completionKeymap,
                ...lintKeymap,
                indentWithTab,
            ]),
            theme,
            EditorView.updateListener.of((update) => {
                if (update.docChanged) onChange(update.state.doc.toString())
            }),
        ],
    })
}

/** Creates the editor in `parent`. */
export function createCodeEditor(
    parent: HTMLElement,
    options: CodeEditorOptions,
): CodeEditor {
    const view = new EditorView({ parent, state: createEditorState(options) })
    return controlCodeEditor(view, options)
}

/** The playground's methods on `view`, whose state was made from `options`. */
export function controlCodeEditor(
    view: EditorView,
    options: CodeEditorOptions,
): CodeEditor {
    // What the next loaded document's state is made from.
    let current = options
    return {
        setSource: (next) => {
            if (view.state.doc.toString() === next) return
            // A new state, not a change: undo must neither bring back the
            // previous document nor replay its edits on this one. It does
            // not reach the update listener, so it is no edit by the user.
            current = { ...current, source: next }
            view.setState(createEditorState(current))
        },
        setFile: (next) => {
            current = { ...current, file: next }
            view.dispatch({
                effects: language.reconfigure(languageFor(next)),
            })
        },
        setReadOnly: (next) => {
            current = { ...current, readOnly: next }
            view.dispatch({ effects: editable.reconfigure(readOnlyFor(next)) })
        },
        setDiagnostics: (diagnostics) => {
            view.dispatch(
                setDiagnostics(
                    view.state,
                    toDiagnostics(view.state.doc, diagnostics),
                ),
            )
        },
        reveal: (location) => {
            const range = locationRange(view.state.doc, location)
            if (range === undefined) return
            view.dispatch({
                selection: EditorSelection.cursor(range.from),
                effects: EditorView.scrollIntoView(range.from, {
                    y: 'center',
                }),
            })
            view.focus()
        },
        destroy: () => view.destroy(),
    }
}
