import type {
    Completion,
    CompletionContext,
    CompletionResult,
} from '@codemirror/autocomplete'
import { completionPath } from '@codemirror/lang-javascript'
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language'
import type { ChangeSpec, EditorState } from '@codemirror/state'
import type { EditorView } from '@codemirror/view'
import * as pdf from '@rentnerkev/pdf'

// Completion of @rentnerkev/pdf's exports in the editor: components,
// factories and helpers, read from the package instance the playground
// runs, so the list always matches it. Picking a name that is not imported
// yet adds it to the document's import from '@rentnerkev/pdf'.

const packageName = '@rentnerkev/pdf'

function isClass(value: unknown): boolean {
    return (
        typeof value === 'function' &&
        /^class\b/.test(Function.prototype.toString.call(value))
    )
}

function describeExport(
    name: string,
    value: unknown,
): Pick<Completion, 'type' | 'detail' | 'boost'> {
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

type SyntaxNode = ReturnType<typeof syntaxTree>['topNode']

function childrenOf(node: SyntaxNode): SyntaxNode[] {
    const children: SyntaxNode[] = []
    for (
        let child = node.firstChild;
        child !== null;
        child = child.nextSibling
    ) {
        children.push(child)
    }
    return children
}

/** The names a pattern such as `{ a, b: [c] }` defines. */
function patternNames(pattern: SyntaxNode): SyntaxNode[] {
    const names: SyntaxNode[] = []
    pattern.cursor().iterate(({ name, node }) => {
        if (name === 'VariableDefinition') names.push(node)
    })
    return names
}

/**
 * The values an import binds: none for `import type`, none for a
 * `type Name` in its braces, and `T` for `Text as T`.
 */
function importedNames(declaration: SyntaxNode): SyntaxNode[] {
    if (declaration.getChild('type') !== null) return []
    const names: SyntaxNode[] = []
    for (const part of childrenOf(declaration)) {
        if (part.name === 'VariableDefinition') names.push(part)
        if (part.name !== 'ImportGroup') continue
        let typeOnly = false
        for (const item of childrenOf(part)) {
            if (item.name === 'type') typeOnly = true
            else if (item.name === ',') typeOnly = false
            else if (item.name === 'VariableDefinition' && !typeOnly) {
                names.push(item)
            }
        }
    }
    return names
}

/** The values a top-level statement binds. */
function boundNames(statement: SyntaxNode): SyntaxNode[] {
    switch (statement.name) {
        case 'ExportDeclaration':
            return childrenOf(statement).flatMap(boundNames)
        case 'ImportDeclaration':
            return importedNames(statement)
        case 'FunctionDeclaration':
        case 'ClassDeclaration':
            return statement.getChildren('VariableDefinition')
        case 'VariableDeclaration':
            // The names and patterns, not the values given to them.
            return childrenOf(statement).flatMap((part) =>
                part.name === 'VariableDefinition'
                    ? [part]
                    : part.name.endsWith('Pattern')
                      ? patternNames(part)
                      : [],
            )
        default:
            return []
    }
}

/**
 * Whether the document binds `name` as a value at its top level: imported
 * or declared there. Names in comments, strings and type imports are not.
 */
function isDefined(state: EditorState, name: string): boolean {
    const tree =
        ensureSyntaxTree(state, state.doc.length, 100) ?? syntaxTree(state)
    return childrenOf(tree.topNode)
        .flatMap(boundNames)
        .some((node) => state.sliceDoc(node.from, node.to) === name)
}

// A comment at the end of an import's names: `// main` or `/* main */`.
const trailingComment = /(?:\/\/[^\n]*|\/\*(?:(?!\*\/)[\s\S])*\*\/)$/

/** `names` up to its last name or comma: without the comments after it. */
function withoutTrailingComments(names: string): string {
    let code = names.trimEnd()
    for (
        let comment = trailingComment.exec(code);
        comment !== null;
        comment = trailingComment.exec(code)
    ) {
        code = code.slice(0, comment.index).trimEnd()
    }
    return code
}

/**
 * The change that imports `name` from '@rentnerkev/pdf': added to the
 * first value import of the package, or a new import after the last one.
 */
export function addImport(
    state: EditorState,
    name: string,
): ChangeSpec | undefined {
    if (isDefined(state, name)) return undefined
    const text = state.doc.toString()
    for (const match of text.matchAll(importStatement)) {
        const [statement, typeOnly, list = ''] = match
        if (typeOnly !== undefined) continue
        const listStart = match.index + statement.indexOf('{') + 1
        const content = list.trimEnd()
        const end = listStart + content.length
        const names = withoutTrailingComments(content)
        const trailingComma = names.endsWith(',')
        if (list.includes('\n')) {
            const indent = /\n([^\S\n]*)\S/.exec(list)?.[1] ?? '    '
            const line = `\n${indent}${name}`
            if (names === '') return { from: end, insert: line }
            if (trailingComma) return { from: end, insert: `${line},` }
            // The comma follows the last name, not a comment after it.
            const last = listStart + names.length
            return last === end
                ? { from: end, insert: `,${line}` }
                : [
                      { from: last, insert: ',' },
                      { from: end, insert: line },
                  ]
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

function inPackageImport(state: EditorState, pos: number): boolean {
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
