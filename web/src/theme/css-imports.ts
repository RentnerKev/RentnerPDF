import type { CssImport, ImportKind } from './Types/css-imports.types.ts'

/** The code units matched by ECMAScript's whitespace character class. */
function isSpace(code: number): boolean {
    return (
        (code >= 0x09 && code <= 0x0d) ||
        code === 0x20 ||
        code === 0xa0 ||
        code === 0x1680 ||
        (code >= 0x2000 && code <= 0x200a) ||
        code === 0x2028 ||
        code === 0x2029 ||
        code === 0x202f ||
        code === 0x205f ||
        code === 0x3000 ||
        code === 0xfeff
    )
}

/** The index after a string starting at `start` (its quote). */
function skipString(css: string, start: number): number {
    const quote = css[start]
    let index = start + 1
    while (index < css.length && css[index] !== quote) {
        index += css[index] === '\\' ? 2 : 1
    }
    return Math.min(index + 1, css.length)
}

/** The index after a comment starting at `start`, or the end of the text. */
function skipComment(css: string, start: number): number {
    const end = css.indexOf('*/', start + 2)
    return end === -1 ? css.length : end + 2
}

/** Reads a string literal's content; an unterminated one runs to the end. */
function unquote(literal: string): string {
    return literal.length > 1 && literal.endsWith(literal.charAt(0))
        ? literal.slice(1, -1)
        : literal.slice(1)
}

/** Splits `url(x) layer(base) print` into the specifier and the rest. */
function parsePrelude(prelude: string): CssImport | undefined {
    const text = prelude.trim()
    let specifier: string
    let rest: string
    let url = false
    if (text.startsWith('"') || text.startsWith("'")) {
        const end = skipString(text, 0)
        specifier = unquote(text.slice(0, end))
        rest = text.slice(end)
    } else if (/^url\(/i.test(text)) {
        let start = 4
        while (start < text.length && isSpace(text.charCodeAt(start)))
            start += 1
        // A quoted argument may contain `)`: the string ends it, not the
        // first parenthesis.
        const quoted = text[start] === '"' || text[start] === "'"
        const end = quoted ? skipString(text, start) : start
        const close = text.indexOf(')', end)
        if (close === -1) return undefined
        specifier = quoted
            ? unquote(text.slice(start, end))
            : text.slice(start, close).trim()
        rest = text.slice(close + 1)
        url = true
    } else {
        return undefined
    }
    const media = rest
        .replace(
            /\b(?:layer|supports|source|theme|prefix)\((?:[^()]|\([^()]*\))*\)/gi,
            ' ',
        )
        .replace(/\blayer\b/gi, ' ')
        .trim()
        .replace(/\s+/g, ' ')
    return { specifier, url, media }
}

/**
 * The top-level `@import` statements of a stylesheet, in order. Comments,
 * strings and blocks are skipped; nothing is fetched.
 */
export function cssImports(css: string): CssImport[] {
    const imports: CssImport[] = []
    let depth = 0
    let index = 0
    while (index < css.length) {
        const character = css[index]
        if (character === '/' && css[index + 1] === '*') {
            index = skipComment(css, index)
        } else if (character === '"' || character === "'") {
            index = skipString(css, index)
        } else if (character === '{') {
            depth += 1
            index += 1
        } else if (character === '}') {
            depth = Math.max(0, depth - 1)
            index += 1
        } else if (
            depth === 0 &&
            character === '@' &&
            css.slice(index + 1, index + 7).toLowerCase() === 'import' &&
            (isSpace(css.charCodeAt(index + 7)) ||
                css[index + 7] === '"' ||
                css[index + 7] === "'" ||
                css[index + 7] === 'u')
        ) {
            let end = index + 7
            while (end < css.length && css[end] !== ';' && css[end] !== '{') {
                if (css[end] === '"' || css[end] === "'")
                    end = skipString(css, end)
                else if (css[end] === '/' && css[end + 1] === '*')
                    end = skipComment(css, end)
                else end += 1
            }
            const parsed = parsePrelude(css.slice(index + 7, end))
            if (parsed !== undefined) imports.push(parsed)
            index = end
        } else {
            index += 1
        }
    }
    return imports
}

/** Whether an import's media query list applies to paper. */
export function appliesToPrint(media: string): boolean {
    return (
        media === '' ||
        media
            .split(',')
            .map((query) =>
                query
                    .trim()
                    .toLowerCase()
                    .replace(/^only\s+/, ''),
            )
            .some((query) => query === 'print' || query === 'all')
    )
}

/** How `themeFromCssFile()` treats an import specifier. */
export function importKind({ specifier, url }: CssImport): ImportKind {
    if (
        /^[a-z][a-z0-9+.-]*:/i.test(specifier) &&
        !/^[a-z]:[\\/]/i.test(specifier)
    ) {
        return specifier.toLowerCase().startsWith('file:')
            ? 'refused'
            : 'skipped'
    }
    if (
        specifier.startsWith('/') ||
        specifier.startsWith('\\') ||
        /^[a-z]:[\\/]/i.test(specifier)
    ) {
        return 'refused'
    }
    if (specifier.startsWith('./') || specifier.startsWith('../')) {
        return 'relative'
    }
    if (url) return 'relative'
    if (
        specifier === 'tailwindcss' ||
        specifier.startsWith('tailwindcss/') ||
        specifier === '@rentnerkev/pdf/tailwind.css'
    ) {
        return 'built-in'
    }
    if (specifier.startsWith('@rentnerkev/')) return 'package'
    // Like a browser, Vite and Tailwind CSS, `tokens.css` is first a file
    // next to the importer; without one, it is a package.
    const target = specifier.split(/[?#]/, 1)[0] ?? specifier
    return !specifier.startsWith('@') && target.toLowerCase().endsWith('.css')
        ? 'bare'
        : 'skipped'
}
