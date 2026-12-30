// `file('logo.png')`: a file of the project that the engine reads for a
// render. Strings are never read as paths, because they can come from users,
// and neither is anything that JSON can hold: the mark is a symbol, which it
// cannot write. It is registered, so a second copy of this module, such as
// the one of a development server, knows it too.
import type { FileSource } from './Types/input.types.ts'

export const FILE: unique symbol = Symbol.for('@rentnerkev/pdf/file')

/**
 * A file of your project, for `src` of `<Image>` and `<Svg>`, `background`,
 * `letterhead` and attachments: `<Image src={file('logo.png')} />`.
 *
 * The path starts at the working directory, or pass a `file:` URL such as
 * `new URL('./logo.png', import.meta.url)`. The file is read when it is
 * rendered, once per render, so this only works where there is a disk: on
 * Node.js and Bun, not in a browser or a Cloudflare Worker.
 *
 * Never pass a value from a user: it could show any file of your server.
 */
export function file(path: string | URL): FileSource {
    return { [FILE]: path }
}

export function isFileSource(value: unknown): value is FileSource {
    return typeof value === 'object' && value !== null && FILE in value
}
