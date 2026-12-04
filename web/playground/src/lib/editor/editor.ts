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
import {
    Annotation,
    Compartment,
    EditorSelection,
    EditorState,
} from '@codemirror/state'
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

/** Marks changes the playground made, so they are not reported as edits. */
const external = Annotation.define<boolean>()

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

/** Creates the editor in `parent`. */
export function createCodeEditor(
    parent: HTMLElement,
    { source, file, readOnly, onChange }: CodeEditorOptions,
): CodeEditor {
    const language = new Compartment()
    const editable = new Compartment()
    const view = new EditorView({
        parent,
        state: EditorState.create({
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
                    if (
                        update.docChanged &&
                        !update.transactions.some((transaction) =>
                            transaction.annotation(external),
                        )
                    ) {
                        onChange(update.state.doc.toString())
                    }
                }),
            ],
        }),
    })

    return {
        setSource: (next) => {
            if (view.state.doc.toString() === next) return
            view.dispatch({
                changes: { from: 0, to: view.state.doc.length, insert: next },
                selection: EditorSelection.cursor(0),
                annotations: external.of(true),
            })
        },
        setFile: (next) => {
            view.dispatch({
                effects: language.reconfigure(languageFor(next)),
            })
        },
        setReadOnly: (next) => {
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
