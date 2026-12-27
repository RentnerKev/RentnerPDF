import { utf8Encoder } from './bytes.ts'

/** A name that every system can save a file under. */
export function safeFileName(name: string): string {
    // `Cs` are halves of characters, which no header or file name can hold.
    return name.replace(/[\\/:*?"<>|\p{Cc}\p{Cs}]/gu, '_').trim()
}

/** File systems take 255 bytes, and browsers add a number to a name. */
const maxNameBytes = 200

/** The name, shortened before its extension and never within a character. */
export function shortFileName(name: string): string {
    const extension = /\.[^.]{1,20}$/.exec(name)?.[0] ?? ''
    const stem = name.slice(0, name.length - extension.length)
    const space = maxNameBytes - utf8Encoder().encode(extension).length
    const { read } = utf8Encoder().encodeInto(stem, new Uint8Array(space))
    return stem.slice(0, read) + extension
}
