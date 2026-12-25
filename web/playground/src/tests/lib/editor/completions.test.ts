// The editor completes @rentnerkev/pdf's exports and imports a picked name.
import { describe, expect, test } from 'bun:test'
import { CompletionContext } from '@codemirror/autocomplete'
import { javascript } from '@codemirror/lang-javascript'
import { ensureSyntaxTree } from '@codemirror/language'
import { EditorState, type TransactionSpec } from '@codemirror/state'
import type { EditorView } from '@codemirror/view'
import {
    addImport,
    packageCompletions,
    packageExports,
} from '../../../lib/editor/completions.ts'

const stateOf = (doc: string): EditorState => {
    const state = EditorState.create({
        doc,
        extensions: [javascript({ typescript: true, jsx: true })],
    })
    ensureSyntaxTree(state, state.doc.length, 5000)
    return state
}

const applied = (doc: string, name: string): string => {
    const state = stateOf(doc)
    const change = addImport(state, name)
    return change === undefined
        ? doc
        : state.update({ changes: change }).state.doc.toString()
}

/** Completions at the cursor, the one `|` in `doc`. */
const complete = (doc: string, explicit = false) => {
    const pos = doc.indexOf('|')
    if (pos === -1 || doc.includes('|', pos + 1))
        throw new Error('Mark the cursor with exactly one |')
    const state = stateOf(doc.slice(0, pos) + doc.slice(pos + 1))
    return packageCompletions(new CompletionContext(state, pos, explicit))
}

/** Picks `name` at the `|` in `doc`; `|` marks the cursor afterwards. */
const pick = (doc: string, name: string): string => {
    const pos = doc.indexOf('|')
    const result = complete(doc)
    const option = result?.options.find(({ label }) => label === name)
    const apply = option?.apply
    if (result == null || option === undefined || typeof apply !== 'function')
        throw new Error(`No completion applies ${name}`)
    let state = stateOf(doc.slice(0, pos) + doc.slice(pos + 1))
    // apply() only reads the state and dispatches, so it needs no DOM.
    const view = {
        get state() {
            return state
        },
        dispatch: (spec: TransactionSpec) => {
            state = state.update(spec).state
        },
    }
    apply(view as unknown as EditorView, option, result.from, pos)
    const text = state.doc.toString()
    const head = state.selection.main.head
    return `${text.slice(0, head)}|${text.slice(head)}`
}

describe('packageExports', () => {
    test('lists the components and functions of the package', () => {
        expect(packageExports).toEqual(
            expect.arrayContaining([
                'Document',
                'Page',
                'Text',
                'Table',
                'createWorkerEngine',
                'RentnerPdfError',
            ]),
        )
    })
})

describe('addImport', () => {
    test('adds the name to a multi-line import', () => {
        expect(
            applied(
                "import {\n    Document,\n    Page,\n} from '@rentnerkev/pdf'\n",
                'Text',
            ),
        ).toBe(
            "import {\n    Document,\n    Page,\n    Text,\n} from '@rentnerkev/pdf'\n",
        )
    })

    test('puts the comma after the last name, not in its comment', () => {
        expect(
            applied(
                "import {\n    Document,\n    Page // main page\n} from '@rentnerkev/pdf'\n",
                'Text',
            ),
        ).toBe(
            "import {\n    Document,\n    Page, // main page\n    Text\n} from '@rentnerkev/pdf'\n",
        )
        expect(
            applied(
                "import {\n    Page /* main */ // page\n    // more to come\n} from '@rentnerkev/pdf'\n",
                'Text',
            ),
        ).toBe(
            "import {\n    Page, /* main */ // page\n    // more to come\n    Text\n} from '@rentnerkev/pdf'\n",
        )
        expect(
            applied(
                "import {\n    Page, // main page\n} from '@rentnerkev/pdf'\n",
                'Text',
            ),
        ).toBe(
            "import {\n    Page, // main page\n    Text,\n} from '@rentnerkev/pdf'\n",
        )
        expect(
            applied(
                "import { Page, /* main */ } from '@rentnerkev/pdf'",
                'Text',
            ),
        ).toBe("import { Page, /* main */ Text, } from '@rentnerkev/pdf'")
    })

    test('adds the name to a single-line import', () => {
        expect(
            applied("import { Document } from '@rentnerkev/pdf'", 'Page'),
        ).toBe("import { Document, Page } from '@rentnerkev/pdf'")
    })

    test('adds an import after the last one, or at the top', () => {
        expect(applied("import x from './x'\n\nconst a = 1", 'Text')).toBe(
            "import x from './x'\nimport { Text } from '@rentnerkev/pdf'\n\nconst a = 1",
        )
        expect(applied('const a = 1', 'Text')).toBe(
            "import { Text } from '@rentnerkev/pdf'\nconst a = 1",
        )
    })

    test('skips names that are imported or declared, and type-only imports', () => {
        const imported = "import { Text as T, Page } from '@rentnerkev/pdf'"
        expect(applied(imported, 'Page')).toBe(imported)
        expect(applied('function Text() {}', 'Text')).toBe('function Text() {}')
        expect(
            applied(
                "import type { PdfNode } from '@rentnerkev/pdf'\nimport { Page } from '@rentnerkev/pdf'",
                'Text',
            ),
        ).toBe(
            "import type { PdfNode } from '@rentnerkev/pdf'\nimport { Page, Text } from '@rentnerkev/pdf'",
        )
    })

    test('imports names that only appear under an alias, as types or in comments', () => {
        expect(
            applied("import { Text as T } from '@rentnerkev/pdf'", 'Text'),
        ).toBe("import { Text as T, Text } from '@rentnerkev/pdf'")
        expect(
            applied(
                "import { type RentnerPdfError, Page } from '@rentnerkev/pdf'",
                'RentnerPdfError',
            ),
        ).toBe(
            "import { type RentnerPdfError, Page, RentnerPdfError } from '@rentnerkev/pdf'",
        )
        expect(
            applied(
                "// function Text is drawn below\nconst a = 'class Text'",
                'Text',
            ),
        ).toBe(
            "import { Text } from '@rentnerkev/pdf'\n// function Text is drawn below\nconst a = 'class Text'",
        )
    })

    test('skips names that the document declares at its top level', () => {
        for (const doc of [
            'export function Text() {}',
            'export default class Text {}',
            'const { Text } = values',
            'let [, Text] = values',
            "import Text from './text'",
            "import * as Text from './text'",
        ]) {
            expect(applied(doc, 'Text')).toBe(doc)
        }
    })
})

describe('packageCompletions', () => {
    test('completes names and JSX tags, not members, strings or comments', () => {
        expect(complete('const a = Tex|')?.from).toBe(10)
        expect(complete('export default <Tex|')?.options).toEqual(
            expect.arrayContaining([
                expect.objectContaining({ label: 'Text', detail: 'component' }),
            ]),
        )
        expect(complete('a.Tex|')).toBeNull()
        expect(complete("const a = 'Tex|'")).toBeNull()
        expect(complete('// Tex|')).toBeNull()
    })

    test('completes inside the package import without adding another', () => {
        const result = complete("import { Tex| } from '@rentnerkev/pdf'")
        const text = result?.options.find((option) => option.label === 'Text')
        expect(text).toBeDefined()
        expect(text?.apply).toBeUndefined()
    })

    test('leaves the cursor after the picked name when importing it above', () => {
        expect(
            pick(
                "import { Document } from '@rentnerkev/pdf'\nexport default <Tex|",
                'Text',
            ),
        ).toBe(
            "import { Document, Text } from '@rentnerkev/pdf'\nexport default <Text|",
        )
        expect(pick('export default <Tex|', 'Text')).toBe(
            "import { Text } from '@rentnerkev/pdf'\nexport default <Text|",
        )
        expect(
            pick(
                "import { Text } from '@rentnerkev/pdf'\nconst a = Pa|",
                'Page',
            ),
        ).toBe("import { Text, Page } from '@rentnerkev/pdf'\nconst a = Page|")
        expect(
            pick(
                "import {\n    Page // main page\n} from '@rentnerkev/pdf'\nconst a = Tex|",
                'Text',
            ),
        ).toBe(
            "import {\n    Page, // main page\n    Text\n} from '@rentnerkev/pdf'\nconst a = Text|",
        )
    })
})
