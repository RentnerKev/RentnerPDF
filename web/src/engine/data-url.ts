// `data:` URLs as sources of images, SVGs and fonts: what a bundler makes of
// `import photo from './photo.jpg?inline'`. Every other URL and every path
// stays outside, because the engine loads nothing.
import { utf8Encoder } from './bytes.ts'

const percentEncoded = /(?:%[\da-f]{2})+/gi

export function isDataUrl(source: string): boolean {
    return /^data:/i.test(source)
}

/**
 * The content of a `data:` URL, in base64 or as percent-encoded text;
 * `undefined` for a broken one. As in browsers, the content decides what it
 * is, not the type in the URL.
 */
export function dataUrlBytes(url: string): Uint8Array<ArrayBuffer> | undefined {
    const comma = url.indexOf(',')
    if (comma === -1) return undefined
    try {
        // A `%` that encodes nothing stays, as in `width="100%"`.
        const content = url
            .slice(comma + 1)
            .replace(percentEncoded, (encoded) => decodeURIComponent(encoded))
        if (!/;\s*base64\s*$/i.test(url.slice(0, comma)))
            return utf8Encoder().encode(content)
        const binary = atob(content)
        const bytes = new Uint8Array(binary.length)
        for (let index = 0; index < binary.length; index += 1) {
            bytes[index] = binary.charCodeAt(index)
        }
        return bytes
    } catch {
        return undefined
    }
}

/** The message for a broken `data:` URL; the URL itself can be megabytes long. */
export function brokenDataUrl(name: string, example: string): string {
    return `${name} is a broken data URL; it must look like "${example}", with valid content`
}
