// Keeps the code blocks of the guides in docs/ identical to type-checked,
// tested snippet files. A block is preceded by a marker comment:
//
//     <!-- snippet: web/src/tests/docs/usage/engine.tsx#create -->
//     ```tsx
//     …the lines between `// #region create` and `// #endregion create`…
//     ```
//
// Without `#name` the block is the whole file without its region lines.
// Code that is not ours (React-PDF in the migration notes) is marked
// `<!-- not-checked: reason -->`. Every TypeScript or JavaScript block needs
// one of the two markers, so nothing unchecked slips in.

/** The guides whose code blocks come from snippet files. */
export const snippetDocuments = [
    'README.md',
    'docs/usage.md',
    'docs/migrating-from-react-pdf.md',
    'docs/migrating-from-pdfmake.md',
    'docs/migrating-from-pdfkit.md',
    'docs/recipes/nextjs.md',
    'docs/recipes/tanstack-start.md',
    'docs/recipes/zugferd.md',
    'docs/recipes/invoice-viewer.md',
    'docs/recipes/node-and-bun.md',
    'docs/recipes/cloudflare-workers.md',
] as const

/** Languages whose code blocks must carry a marker. */
const checkedLanguages: ReadonlySet<string> = new Set([
    'ts',
    'tsx',
    'typescript',
    'js',
    'jsx',
    'javascript',
])

interface SnippetReference {
    /** File path from the repository root. */
    readonly file: string
    /** Region name; `undefined` takes the whole file. */
    readonly region: string | undefined
}

interface CodeBlock {
    /** Line of the opening fence, from 1. */
    readonly line: number
    readonly language: string
    /** The block's lines, without the fences. */
    readonly content: string
    /** Index of the first content line in the document's lines. */
    readonly start: number
    /** Index of the closing fence in the document's lines. */
    readonly end: number
    readonly marker:
        | { readonly kind: 'snippet'; readonly reference: SnippetReference }
        | { readonly kind: 'not-checked'; readonly reason: string }
        | undefined
}

const snippetMarker = /^<!-- snippet: ([^\s#]+)(?:#([\w-]+))? -->$/
const notCheckedMarker = /^<!-- not-checked: (.+) -->$/
const fence = /^(`{3,}|~{3,})([\w-]*)\s*$/
const regionStart = /^\s*\/\/ #region ([\w-]+)\s*$/
const regionEnd = /^\s*\/\/ #endregion(?: ([\w-]+))?\s*$/

const markerOf = (line: string | undefined): CodeBlock['marker'] => {
    const trimmed = line?.trim() ?? ''
    const snippet = snippetMarker.exec(trimmed)
    if (snippet?.[1] !== undefined) {
        return {
            kind: 'snippet',
            reference: { file: snippet[1], region: snippet[2] },
        }
    }
    const notChecked = notCheckedMarker.exec(trimmed)
    if (notChecked?.[1] !== undefined) {
        return { kind: 'not-checked', reason: notChecked[1] }
    }
    return undefined
}

/** The fenced code blocks of a Markdown document with their markers. */
function codeBlocks(markdown: string): CodeBlock[] {
    const lines = markdown.split('\n')
    const blocks: CodeBlock[] = []
    let index = 0
    while (index < lines.length) {
        const opening = fence.exec(lines[index] ?? '')
        if (opening === null) {
            index += 1
            continue
        }
        const [, ticks = '', language = ''] = opening
        let end = index + 1
        while (end < lines.length && (lines[end] ?? '').trim() !== ticks) {
            end += 1
        }
        let previous = index - 1
        while (previous >= 0 && (lines[previous] ?? '').trim() === '') {
            previous -= 1
        }
        blocks.push({
            line: index + 1,
            language,
            content: lines.slice(index + 1, end).join('\n'),
            start: index + 1,
            end,
            marker: markerOf(lines[previous]),
        })
        index = end + 1
    }
    return blocks
}

const dedent = (lines: readonly string[]): string[] => {
    const indents = lines
        .filter((line) => line.trim() !== '')
        .map((line) => line.length - line.trimStart().length)
    const indent = indents.length === 0 ? 0 : Math.min(...indents)
    return lines.map((line) => line.slice(indent))
}

const trimBlankLines = (lines: readonly string[]): string[] => {
    let start = 0
    let end = lines.length
    while (start < end && lines[start]?.trim() === '') start += 1
    while (end > start && lines[end - 1]?.trim() === '') end -= 1
    return lines.slice(start, end)
}

/**
 * The code a reference shows: the lines of its region (dedented), or the
 * whole file without region lines. Throws when the region is missing.
 */
function snippetCode(source: string, reference: SnippetReference): string {
    const lines = source.replaceAll('\r\n', '\n').split('\n')
    if (reference.region === undefined) {
        return trimBlankLines(
            lines.filter(
                (line) => !regionStart.test(line) && !regionEnd.test(line),
            ),
        ).join('\n')
    }
    const start = lines.findIndex(
        (line) => regionStart.exec(line)?.[1] === reference.region,
    )
    if (start === -1) {
        throw new Error(`${reference.file} has no region '${reference.region}'`)
    }
    const end = lines.findIndex((line, index) => {
        if (index <= start) return false
        const match = regionEnd.exec(line)
        return (
            match !== null &&
            (match[1] === undefined || match[1] === reference.region)
        )
    })
    if (end === -1) {
        throw new Error(
            `${reference.file} does not close region '${reference.region}'`,
        )
    }
    const body = lines
        .slice(start + 1, end)
        .filter((line) => !regionStart.test(line) && !regionEnd.test(line))
    return trimBlankLines(dedent(body)).join('\n')
}

interface SnippetProblem {
    readonly line: number
    readonly message: string
}

/**
 * Rewrites every marked block with its snippet's current code and reports
 * blocks without a marker.
 */
export function syncSnippets(
    markdown: string,
    readSource: (file: string) => string,
): { readonly markdown: string; readonly problems: SnippetProblem[] } {
    const lines = markdown.split('\n')
    const problems: SnippetProblem[] = []
    // Replace from the end so earlier indices stay valid.
    for (const block of codeBlocks(markdown).toReversed()) {
        if (block.marker === undefined) {
            if (checkedLanguages.has(block.language)) {
                problems.push({
                    line: block.line,
                    message: `a ${block.language} block needs a snippet or not-checked marker`,
                })
            }
            continue
        }
        if (block.marker.kind === 'not-checked') continue
        const { reference } = block.marker
        let code: string
        try {
            code = snippetCode(readSource(reference.file), reference)
        } catch (error) {
            problems.push({
                line: block.line,
                message: error instanceof Error ? error.message : String(error),
            })
            continue
        }
        lines.splice(block.start, block.end - block.start, ...code.split('\n'))
    }
    return { markdown: lines.join('\n'), problems: problems.toReversed() }
}
