// The files of the project on a disk: the fonts of an engine, and what
// `file()` marks in a document.
import { projectFiles } from './asset-base.ts'
import { errorMessage } from './errors.ts'
import { FILE } from '../ir/file-source.ts'
import type { FileSource } from '../ir/Types/input.types.ts'

/** A URL starts like `https:`; a single letter is a drive of Windows. */
const SCHEME = /^[a-z][a-z\d+.-]+:/i

export function isPath(place: string | URL): place is string {
    return typeof place === 'string' && !SCHEME.test(place)
}

/** Whether only a disk has the file: it is a path or a `file:` URL. */
export function isOnDisk(place: string | URL): boolean {
    return isPath(place) || /^file:/i.test(String(place))
}

/** Why `place` could not be read, with its full path. */
export function readingProblem(place: string | URL, error: unknown): string {
    const full = isPath(place)
        ? globalThis.process.getBuiltinModule('path').resolve(place)
        : String(place)
    if (!(error instanceof Error && 'code' in error && error.code === 'ENOENT'))
        return `cannot read ${full}: ${errorMessage(error)}`
    return full === String(place)
        ? `there is no file ${full}`
        : `there is no file ${full}. A path starts at the working directory`
}

/**
 * The bytes of a `file()`. They are read synchronously, because the document
 * is encoded that way, for `renderSync()` as well.
 */
export function readFileSource(
    { [FILE]: place }: FileSource,
    invalid: (message: string) => Error,
): Uint8Array {
    const isText = typeof place === 'string' && place !== ''
    if (!isText && !(place instanceof URL))
        throw invalid(
            `file() takes the path of a file, such as file('logo.png'), or a file: URL`,
        )
    if (!isOnDisk(place))
        throw invalid(
            `file() reads from the disk; pass the bytes or a data URL instead of ${String(place).split('?')[0]?.slice(0, 200)}`,
        )
    const files = projectFiles()
    if (files === undefined)
        throw invalid(
            `file() needs the disk of a server, which a browser and a Cloudflare Worker do not have: import or fetch ${String(place)} and pass its bytes or a data URL`,
        )
    try {
        const bytes = files.readFileSync(isPath(place) ? place : new URL(place))
        return new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength)
    } catch (error) {
        throw invalid(readingProblem(place, error))
    }
}
