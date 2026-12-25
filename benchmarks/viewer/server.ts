import { createHash } from 'node:crypto'
import { readdirSync, readFileSync } from 'node:fs'
import {
    createServer,
    type IncomingMessage,
    type ServerResponse,
} from 'node:http'
import { extname, resolve } from 'node:path'
import { brotliCompressSync, constants } from 'node:zlib'

/** How the pages reach the server. */
export const links = {
    /** The loopback device, as fast as it goes. */
    local: undefined,
    /** A connection with 50 ms round trips and 10 Mbit/s. */
    network: { roundTripMs: 50, bytesPerMs: 1250 },
} as const
export type Link = keyof typeof links

const types: Readonly<Record<string, string>> = {
    '.js': 'text/javascript',
    '.mjs': 'text/javascript',
    '.wasm': 'application/wasm',
    '.pdf': 'application/pdf',
}
const chunkBytes = 16 * 1024

interface ServedFile {
    readonly bytes: Buffer
    readonly type: string
    /** What a static host sends instead of code; PDFs go out as they are. */
    readonly brotli?: Buffer
    /** Viewers join byte ranges only with a strong tag of the file. */
    readonly tag: string
}

function pause(ms: number) {
    return new Promise<void>((done) => {
        setTimeout(done, Math.max(0, ms))
    })
}

/** The byte range of a `Range` header, for one range of a file. */
function byteRange(
    header: string | undefined,
    length: number,
): [number, number] | undefined {
    const [, first, last] = /^bytes=(\d+)-(\d*)$/.exec(header ?? '') ?? []
    if (first === undefined) return undefined
    const start = Number(first)
    const end = last ? Math.min(Number(last) + 1, length) : length
    return start < end ? [start, end] : undefined
}

/**
 * The static host of the measured pages: brotli for code, which browsers may
 * keep, and entity tags and byte ranges for PDFs, which they may not. Each
 * viewer decides what it asks for.
 */
export class PageServer {
    /** Applies to every file from now on. */
    link: Link = 'local'
    readonly #files = new Map<string, ServedFile>()
    readonly #server
    /** When the last byte of all downloads so far has left the link. */
    #free = 0
    /** Downloads with bytes that wait for the link. */
    #sending = 0

    /** `dynamic` answers a request, or returns false to leave it here. */
    constructor(
        dynamic: (
            path: string,
            request: IncomingMessage,
            response: ServerResponse,
        ) => boolean,
    ) {
        this.#server = createServer((request, response) => {
            const { pathname } = new URL(request.url ?? '/', 'http://localhost')
            if (dynamic(pathname, request, response)) return
            this.#send(pathname, request, response).catch((error: unknown) => {
                console.error(error)
                response.destroy()
            })
        })
    }

    add(path: string, source: string): void {
        const type = types[extname(path)] ?? 'application/octet-stream'
        const bytes = readFileSync(source)
        this.#files.set(path, {
            bytes,
            type,
            tag: `"${createHash('sha256').update(bytes).digest('hex')}"`,
            ...(/javascript|wasm/.test(type) && {
                // The level of a host that compresses while it builds.
                brotli: brotliCompressSync(bytes, {
                    params: { [constants.BROTLI_PARAM_QUALITY]: 9 },
                }),
            }),
        })
    }

    addFolder(path: string, source: string): void {
        for (const entry of readdirSync(source, { withFileTypes: true }))
            if (entry.isFile())
                this.add(path + entry.name, resolve(source, entry.name))
    }

    bytes(path: string): Buffer {
        const file = this.#files.get(path)
        if (!file) throw new Error(`Not served: ${path}`)
        return file.bytes
    }

    /** Listens on a free port and returns the origin. */
    async listen(): Promise<string> {
        await new Promise<void>((ready) => {
            this.#server.listen(0, '127.0.0.1', ready)
        })
        const address = this.#server.address()
        if (!address || typeof address === 'string')
            throw new Error('No benchmark port')
        return `http://127.0.0.1:${address.port}`
    }

    close(): void {
        this.#server.close()
    }

    async #send(
        path: string,
        request: IncomingMessage,
        response: ServerResponse,
    ): Promise<void> {
        const link = links[this.link]
        if (link) await pause(link.roundTripMs)
        const file = this.#files.get(path)
        if (!file) {
            response.writeHead(404).end()
            return
        }
        const range = file.brotli
            ? undefined
            : byteRange(request.headers.range, file.bytes.length)
        const body =
            file.brotli ?? (range ? file.bytes.subarray(...range) : file.bytes)
        response.writeHead(range ? 206 : 200, {
            'Content-Type': file.type,
            'Content-Length': body.length,
            // The names of bundled code change with its content.
            'Cache-Control':
                file.type === types['.pdf']
                    ? 'no-store'
                    : 'public, max-age=31536000, immutable',
            ...(file.brotli
                ? { 'Content-Encoding': 'br' }
                : { 'Accept-Ranges': 'bytes', ETag: file.tag }),
            ...(range && {
                'Content-Range': `bytes ${range[0]}-${range[1] - 1}/${file.bytes.length}`,
            }),
        })
        if (!link) {
            response.end(body)
            return
        }
        // Timers fire late. A busy link keeps its schedule, so late chunks
        // do not lower its rate; an idle one starts over.
        if (this.#sending === 0)
            this.#free = Math.max(this.#free, performance.now())
        this.#sending++
        try {
            for (let sent = 0; sent < body.length; sent += chunkBytes) {
                if (response.destroyed) return
                const chunk = body.subarray(sent, sent + chunkBytes)
                this.#free += chunk.length / link.bytesPerMs
                // eslint-disable-next-line no-await-in-loop -- one link, one chunk at a time
                await pause(this.#free - performance.now())
                response.write(chunk)
            }
        } finally {
            this.#sending--
        }
        response.end()
    }
}
