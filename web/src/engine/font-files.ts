// The fonts of `EngineOptions.fonts` that are a path or a URL: read from the
// disk, or fetched, before an engine starts. `registerFont()` and images take
// no path, because their values can come from users.
import { raceAbort } from './abort.ts'
import { currentLocation, fileSystem } from './asset-base.ts'
import { isDataUrl } from './data-url.ts'
import { errorMessage } from './errors.ts'
import { fontBytes } from './fonts.ts'
import type { FontFile } from './Types/backend.types.ts'
import type { EngineOptions } from './Types/engine.types.ts'

/** A URL starts like `https:`; a single letter is a drive of Windows. */
const SCHEME = /^[a-z][a-z\d+.-]+:/i

/** Whether `font` says where the file is, and has no bytes of it. */
function isPlace(font: unknown): font is string | URL {
    return (
        font instanceof URL ||
        (typeof font === 'string' && font !== '' && !isDataUrl(font))
    )
}

function isPath(place: string | URL): place is string {
    return typeof place === 'string' && !SCHEME.test(place)
}

/** The list, or an empty one; a single font without a list is refused. */
function listed(fonts: EngineOptions['fonts']) {
    if (fonts !== undefined && !Array.isArray(fonts))
        throw new TypeError("fonts must be a list, such as ['fonts/Brand.ttf']")
    return fonts ?? []
}

/** The position of the first font that is a path, or -1. */
export function firstFontPath(fonts: EngineOptions['fonts']): number {
    return listed(fonts).findIndex((font) => isPlace(font) && isPath(font))
}

/** The first font that only a disk has: its name for messages and its path. */
export function firstDiskFont(
    fonts: EngineOptions['fonts'],
): { readonly name: string; readonly place: string } | undefined {
    for (const [index, font] of listed(fonts).entries()) {
        if (isPlace(font) && (isPath(font) || /^file:/i.test(String(font))))
            return { name: `fonts[${index}]`, place: String(font) }
    }
    return undefined
}

/** What to do about a path where there are no files. */
export function noFontFiles(index: number): TypeError {
    return new TypeError(
        `fonts[${index}] is a path, but there are no files here, as in a Cloudflare Worker: pass the bytes of the font (import it as a Data module) or its https: URL`,
    )
}

/** Reads a font from the disk; a path starts at the working directory. */
async function readFont(
    { promises }: NonNullable<ReturnType<typeof fileSystem>>,
    file: string | URL,
    name: string,
): Promise<Uint8Array> {
    try {
        const bytes = await promises.readFile(file)
        return new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength)
    } catch (error) {
        const full =
            typeof file === 'string'
                ? globalThis.process.getBuiltinModule('path').resolve(file)
                : file.href
        const hint =
            full === String(file)
                ? ''
                : '. A path starts at the working directory'
        const isMissing =
            error instanceof Error && 'code' in error && error.code === 'ENOENT'
        throw new Error(
            isMissing
                ? `${name}: there is no file ${full}${hint}`
                : `${name}: cannot read ${full}: ${errorMessage(error)}`,
            { cause: error },
        )
    }
}

async function fetchFont(
    url: URL,
    name: string,
    signal: AbortSignal | undefined,
): Promise<Uint8Array> {
    // The query can hold the token of a signed URL.
    const [shown] = url.href.split('?')
    let response: Response
    try {
        response = await fetch(url, { signal: signal ?? null })
    } catch (error) {
        throw new Error(
            `${name}: cannot load ${shown}: ${errorMessage(error)}`,
            { cause: error },
        )
    }
    if (!response.ok)
        throw new Error(
            `${name}: cannot load ${shown}: HTTP ${response.status}`,
        )
    // Many servers answer a wrong URL with the page of the application.
    if (response.headers.get('content-type')?.startsWith('text/html'))
        throw new Error(
            `${name}: ${shown} is a page and no font; is the file missing on the server?`,
        )
    return new Uint8Array(await response.arrayBuffer())
}

async function loadFont(
    place: FontFile,
    index: number,
    signal: AbortSignal | undefined,
): Promise<Uint8Array> {
    if (place instanceof Uint8Array) return place
    const name = `fonts[${index}]`
    const files = fileSystem()
    const page = currentLocation()
    if (isPath(place)) {
        if (files !== undefined) return readFont(files, place, name)
        if (page === undefined) throw noFontFiles(index)
    }
    let url: URL
    try {
        url = new URL(place, page)
    } catch (error) {
        throw new TypeError(`${name} is no valid URL: ${String(place)}`, {
            cause: error,
        })
    }
    return files !== undefined && url.protocol === 'file:'
        ? readFont(files, url, name)
        : fetchFont(url, name, signal)
}

/** `EngineOptions.fonts`, checked, with the bytes that are there already. */
export function fontFiles(fonts: EngineOptions['fonts']): FontFile[] {
    return listed(fonts).map((font, index) =>
        isPlace(font)
            ? font
            : fontBytes(font, `fonts[${index}]`, 'the path, the URL or '),
    )
}

/** Whether all bytes are there, so that nothing has to be read. */
export function hasAllFonts(
    fonts: readonly FontFile[],
): fonts is readonly Uint8Array[] {
    return fonts.every((font) => font instanceof Uint8Array)
}

/** Reads what {@link fontFiles} has no bytes of, all at once, until `signal` aborts. */
export function readFonts(
    fonts: readonly FontFile[],
    signal?: AbortSignal,
): Promise<Uint8Array[]> {
    return raceAbort(
        Promise.all(fonts.map((font, index) => loadFont(font, index, signal))),
        signal,
    )
}
