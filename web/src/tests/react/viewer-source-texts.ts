// The strings in the source of the viewer, for the tests of its texts.
import { Glob } from 'bun'

/** A string or template in the code. */
export interface SourceText {
    readonly file: string
    /** Its text, with `{}` for each value of a template. */
    readonly text: string
    /** The string before it, when only a comma or a value separates them. */
    readonly key: string | undefined
}

const transpiler = new Bun.Transpiler({
    loader: 'tsx',
    target: 'browser',
    tsconfig: { compilerOptions: { jsx: 'react-jsx' } },
})

/** A regular expression can only start after one of these. */
const beforePattern = /(?:^|[=(,:;!&|?{}[\]>]|\breturn)\s*$/

/**
 * Lists the strings of a file in their order. The transpiler removes types
 * and comments first, and turns the text of JSX into strings.
 */
export function sourceTexts(file: string, source: string): SourceText[] {
    const code = transpiler.transformSync(source)
    const found: SourceText[] = []
    let at = 0
    let last: { readonly text: string; readonly end: number } | undefined

    const readString = (quote: string): string => {
        let text = ''
        at += 1
        while (code[at] !== quote) {
            if (code[at] === '\\') {
                text += code.slice(at, at + 2)
                at += 2
            } else if (quote === '`' && code.startsWith('${', at)) {
                at += 2
                readCode('}')
                text += '{}'
            } else {
                text += code[at]
                at += 1
            }
            if (at > code.length) throw new Error(`${file}: open string`)
        }
        at += 1
        return (
            text
                // Holds the place of a name, as a value of a template does.
                .replaceAll(String.raw`\x00`, '{}')
                .replaceAll(/\\u([\da-f]{4})/gi, (_, hex: string) =>
                    String.fromCharCode(Number.parseInt(hex, 16)),
                )
        )
    }

    /** Reads up to the bracket that closes the current one. */
    function readCode(end: string | undefined): void {
        let depth = 0
        while (at < code.length) {
            const char = code[at]!
            if (char === '"' || char === "'" || char === '`') {
                const key =
                    last && /^\s*,\s*$/.test(code.slice(last.end, at))
                        ? last.text
                        : undefined
                const place = found.length
                const text = readString(char)
                found.splice(place, 0, { file, text, key })
                last = { text, end: at }
                continue
            }
            if (
                char === '/' &&
                beforePattern.test(code.slice(Math.max(0, at - 20), at))
            ) {
                at += /^\/(?:\\.|\[(?:\\.|[^\]\\])*\]|[^/\\[])+\//.exec(
                    code.slice(at),
                )![0].length
                continue
            }
            if (char === '{') depth += 1
            if (char === '}') {
                if (depth === 0 && end === char) {
                    at += 1
                    return
                }
                depth -= 1
            }
            at += 1
        }
    }
    readCode(undefined)
    return found
}

/** The strings in all source files of the viewer. */
export async function viewerSourceTexts(): Promise<SourceText[]> {
    const root = `${import.meta.dir}/../../react`
    const files = [
        ...new Glob(
            '{viewer-*,pdf-viewer*,pdf-preview,page-elements,live-preview}.{ts,tsx}',
        ).scanSync(root),
        ...new Glob('{Hooks,Components}/**/*.{ts,tsx}').scanSync(root),
    ].map((file) => file.replaceAll('\\', '/'))
    const texts = await Promise.all(
        files
            .filter((file) => file !== 'viewer-german.ts')
            .toSorted()
            .map(async (file) =>
                sourceTexts(file, await Bun.file(`${root}/${file}`).text()),
            ),
    )
    return texts.flat()
}
