import { concatBytes, utf8Encoder } from '../engine/bytes.ts'

interface NodeReadableStream extends AsyncIterable<Uint8Array | string> {
    on(event: 'data', listener: (chunk: Uint8Array | string) => void): this
    on(event: 'end', listener: () => void): this
    on(event: 'error', listener: (error: unknown) => void): this
}

/** A Web stream from `prerender` or a Node.js stream from `prerenderToNodeStream`. */
type PreludeStream =
    AsyncIterable<Uint8Array | string> | ReadableStream<Uint8Array>

function isNodeReadable(stream: PreludeStream): stream is NodeReadableStream {
    return typeof Reflect.get(stream, 'on') === 'function'
}

function isWebReadable(
    stream: PreludeStream,
): stream is ReadableStream<Uint8Array> {
    return typeof Reflect.get(stream, 'getReader') === 'function'
}

/**
 * Reads the prelude into one UTF-8 buffer: Node streams through `.on('data')`
 * (avoiding async-iterator overhead), Web streams through a reader (which also
 * handles Safari without `Symbol.asyncIterator`), and other async iterables
 * through `for await`.
 */
export async function readStream(stream: PreludeStream): Promise<Uint8Array> {
    if (isNodeReadable(stream)) {
        return new Promise<Uint8Array>((resolve, reject) => {
            const chunks: Uint8Array[] = []
            let length = 0
            stream.on('data', (chunk) => {
                const bytes =
                    typeof chunk === 'string'
                        ? utf8Encoder().encode(chunk)
                        : chunk
                chunks.push(bytes)
                length += bytes.length
            })
            stream.on('end', () => resolve(concatBytes(chunks, length)))
            stream.on('error', reject)
        })
    }
    if (isWebReadable(stream)) {
        const chunks: Uint8Array[] = []
        let length = 0
        const reader = stream.getReader()
        try {
            for (;;) {
                // eslint-disable-next-line no-await-in-loop -- the reader delivers chunks in order
                const { done, value } = await reader.read()
                if (done) break
                chunks.push(value)
                length += value.length
            }
        } finally {
            reader.releaseLock()
        }
        return concatBytes(chunks, length)
    }
    const chunks: Uint8Array[] = []
    let length = 0
    for await (const chunk of stream) {
        const bytes =
            typeof chunk === 'string' ? utf8Encoder().encode(chunk) : chunk
        chunks.push(bytes)
        length += bytes.length
    }
    return concatBytes(chunks, length)
}
