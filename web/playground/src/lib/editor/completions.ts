import type {
    Completion,
    CompletionContext,
    CompletionResult,
} from '@codemirror/autocomplete'
import { completionPath } from '@codemirror/lang-javascript'
import { syntaxTree } from '@codemirror/language'
import type { ChangeSpec, EditorState } from '@codemirror/state'
import type { EditorView } from '@codemirror/view'
import * as pdf from '@rentnerkev/pdf'

// Completion of @rentnerkev/pdf's exports in the editor: components,
// factories and helpers, read from the package instance the playground
// runs, so the list always matches it. Picking a name that is not imported
// yet adds it to the document's import from '@rentnerkev/pdf'.

const packageName = '@rentnerkev/pdf'

const isClass = (value: unknown): boolean =>
    typeof value === 'function' &&
    /^class\b/.test(Function.prototype.toString.call(value))

const describeExport = (
    name: string,
    value: unknown,
): Pick<Completion, 'type' | 'detail' | 'boost'> => {
    if (isClass(value)) return { type: 'class', detail: 'class' }
    if (typeof value === 'function') {
        return /^[A-Z]/.test(name)
            ? { type: 'type', detail: 'component', boost: 2 }
            : { type: 'function', detail: 'function', boost: 1 }
    }
    return { type: 'constant', detail: typeof value }
}

/** Every value export of the package, sorted by name. */
export const packageExports: readonly string[] = Object.keys(pdf)
    .filter((name) => name !== 'default')
    .toSorted()

const importStatement =
    /import\s+(type\s+)?\{([^}]*)\}\s*from\s*(['"])@rentnerkev\/pdf\3/g
const anyImport = /^\s*import\b[^;]*?from\s*['"][^'"]+['"];?[^\S\n]*$/gm

/** Whether `name` is already imported or declared in the document. */
function isDefined(text: string, name: string): boolean {
    const declared = new RegExp(
        `\\b(?:const|let|var|function|class|import)\\s+${name}\\b|\\bimport\\s*\\{[^}]*\\b${name}\\b[^}]*\\}`,
    )
    return declared.test(text)
}

/**
 * The change that imports `name` from '@rentnerkev/pdf': added to the
 * first value import of the package, or a new import after the last one.
 */
export function addImport(
    state: EditorState,
    name: string,
): ChangeSpec | undefined {
    const text = state.doc.toString()
    if (isDefined(text, name)) return undefined
    for (const match of text.matchAll(importStatement)) {
        const [statement, typeOnly, list = ''] = match
        if (typeOnly !== undefined) continue
        const listStart = match.index + statement.indexOf('{') + 1
        const content = list.trimEnd()
        const end = listStart + content.length
        const trailingComma = content.endsWith(',')
        if (list.includes('\n')) {
            const indent = /\n([^\S\n]*)\S/.exec(list)?.[1] ?? '    '
            return {
                from: end,
                insert: trailingComma
                    ? `\n${indent}${name},`
                    : `,\n${indent}${name}`,
            }
        }
        if (content.trim() === '') {
            return {
                from: listStart,
                to: listStart + list.length,
                insert: ` ${name} `,
            }
        }
        return { from: end, insert: trailingComma ? ` ${name},` : `, ${name}` }
    }
    const imports = [...text.matchAll(anyImport)]
    const last = imports.at(-1)
    const line = `import { ${name} } from '${packageName}'`
    return last === undefined
        ? { from: 0, insert: `${line}\n` }
        : { from: last.index + last[0].length, insert: `\n${line}` }
}

const packageImport = /from\s*(['"])@rentnerkev\/pdf\1/

const inPackageImport = (state: EditorState, pos: number): boolean => {
    for (
        let node = syntaxTree(state).resolveInner(pos, -1).parent;
        node !== null;
        node = node.parent
    ) {
        if (node.name === 'ImportDeclaration') {
            return packageImport.test(state.sliceDoc(node.from, node.to))
        }
    }
    return false
}

/** The option for one export; with `autoImport`, applying it imports it. */
function exportOption(name: string, autoImport: boolean): Completion {
    const option: Completion = {
        label: name,
        ...describeExport(name, Reflect.get(pdf, name)),
    }
    if (!autoImport) return option
    option.apply = (
        view: EditorView,
        _completion: Completion,
        from: number,
        to: number,
    ) => {
        const imported = addImport(view.state, name)
        const changes = view.state.changes([
            { from, to, insert: name },
            ...(imported === undefined ? [] : [imported]),
        ])
        view.dispatch({
            changes,
            // The selection refers to the new document, in which an import
            // above the cursor has moved the name.
            selection: { anchor: changes.mapPos(to, 1) },
            scrollIntoView: true,
            userEvent: 'input.complete',
        })
    }
    return option
}

const withImport = packageExports.map((name) => exportOption(name, true))
const withoutImport = packageExports.map((name) => exportOption(name, false))
const identifier = /^[\w$]*$/

/** Completes the package's exports where a name or JSX tag is typed. */
export function packageCompletions(
    context: CompletionContext,
): CompletionResult | null {
    const word = context.matchBefore(/[\w$]+/)
    const from = word?.from ?? context.pos
    if (inPackageImport(context.state, context.pos)) {
        return word === null && !context.explicit
            ? null
            : { from, options: withoutImport, validFor: identifier }
    }
    const path = completionPath(context)
    if (path === null || path.path.length > 0) return null
    if (word === null && !context.explicit) return null
    return { from, options: withImport, validFor: identifier }
}
