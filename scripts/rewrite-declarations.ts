import { existsSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import {
    isExportDeclaration,
    isExternalModuleReference,
    isImportDeclaration,
    isImportTypeNode,
    isLiteralTypeNode,
    isModuleDeclaration,
    isStringLiteral,
    type Node,
    type SourceFile,
    type StringLiteral,
} from 'typescript/unstable/ast'
import { API } from 'typescript/unstable/async'

/** Gets the literal from an import, re-export, import type or augmentation. */
function moduleSpecifier(node: Node): Node | undefined {
    if (isImportDeclaration(node) || isExportDeclaration(node)) {
        return node.moduleSpecifier
    }
    if (isExternalModuleReference(node)) return node.expression
    if (isImportTypeNode(node) && isLiteralTypeNode(node.argument)) {
        return node.argument.literal
    }
    if (isModuleDeclaration(node)) return node.name
    return undefined
}

function visitRelativeSpecifiers(
    source: SourceFile,
    callback: (literal: StringLiteral) => void,
): void {
    function visit(node: Node): void {
        const literal = moduleSpecifier(node)
        if (
            literal !== undefined &&
            isStringLiteral(literal) &&
            (literal.text.startsWith('./') || literal.text.startsWith('../'))
        ) {
            callback(literal)
        }
        node.forEachChild(visit)
    }
    visit(source)
}

const runtimeExtension: Readonly<Record<string, string>> = {
    '.ts': '.js',
    '.tsx': '.js',
    '.mts': '.mjs',
    '.cts': '.cjs',
}

/**
 * TypeScript 7 rewrites specifiers in JavaScript but can retain source
 * extensions in declarations. Edit the literal ranges from its own AST so
 * documentation, literal types and ordinary strings stay byte-for-byte intact.
 */
export function rewriteDeclaration(source: SourceFile): string {
    const edits: { start: number; end: number; text: string }[] = []
    visitRelativeSpecifiers(source, (literal) => {
        const end = literal.getEnd() - 1
        const raw = source.text.slice(literal.getStart(source) + 1, end)
        const match = /(?:\.d)?(\.[cm]?ts|\.tsx)$/.exec(raw)
        const extension = match?.[1]
        const runtime =
            extension === undefined ? undefined : runtimeExtension[extension]
        if (match !== null && runtime !== undefined) {
            edits.push({ start: end - match[0].length, end, text: runtime })
        }
    })
    let text = source.text
    for (const edit of edits.toSorted((a, b) => b.start - a.start)) {
        text = text.slice(0, edit.start) + edit.text + text.slice(edit.end)
    }
    return text
}

const declarationExtension = /\.d\.[cm]?ts$/

export async function rewriteDeclarations(dir: string): Promise<void> {
    const files = readdirSync(dir, { recursive: true, withFileTypes: true })
        .filter(
            (entry) => entry.isFile() && declarationExtension.test(entry.name),
        )
        .map((entry) => join(entry.parentPath, entry.name))
    await forEachDeclaration(dirname(dir), files, (source) => {
        const rewritten = rewriteDeclaration(source)
        if (rewritten !== source.text) writeFileSync(source.fileName, rewritten)
    })
}

/** Reads declarations through the compiler's portable stream-based API. */
export async function forEachDeclaration(
    cwd: string,
    files: string[],
    visit: (source: SourceFile) => void,
): Promise<void> {
    const api = new API({ cwd })
    try {
        const snapshot = await api.updateSnapshot({ openFiles: files })
        const sources = await Promise.all(
            files.map(async (file) => {
                const project = await snapshot.getDefaultProjectForFile(file)
                const source = await project?.program.getSourceFile(file)
                if (source === undefined)
                    throw new Error(`Cannot parse declaration: ${file}`)
                return source
            }),
        )
        for (const source of sources) visit(source)
    } finally {
        await api.close()
    }
}

/** Checks declaration paths through the same resolution used for .js imports. */
export function assertDeclarationTargets(source: SourceFile): void {
    visitRelativeSpecifiers(source, ({ text: specifier }) => {
        const target = resolve(dirname(source.fileName), specifier)
        const extension = /\.[cm]?js$/.exec(target)?.[0]
        const declaration =
            extension === undefined
                ? undefined
                : target.slice(0, -extension.length) +
                  '.d' +
                  extension.replace('js', 'ts')
        if (declaration === undefined || !existsSync(declaration)) {
            throw new Error(
                `Unresolved declaration import ${specifier} in ${source.fileName}`,
            )
        }
    })
}
