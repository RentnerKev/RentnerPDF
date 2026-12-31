import { expect, test } from 'bun:test'
import { readStream } from '../../react/read-stream.ts'

/** Safari can expose getReader() without a stream's async iterator. */
function withoutIterator(stream: ReadableStream<Uint8Array>) {
    Object.defineProperty(stream, Symbol.asyncIterator, { value: undefined })
    return stream
}

test('reads the Safari prelude in order and releases its reader', async () => {
    const stream = withoutIterator(
        new ReadableStream<Uint8Array>({
            start(controller) {
                controller.enqueue(new Uint8Array([1, 2]))
                controller.enqueue(new Uint8Array([3, 4]))
                controller.close()
            },
        }),
    )
    expect(await readStream(stream)).toEqual(new Uint8Array([1, 2, 3, 4]))
    expect(stream.locked).toBe(false)
})

test('propagates a Safari prelude abort and releases its reader', async () => {
    const abort = new AbortController()
    const reason = new Error('render aborted')
    const stream = withoutIterator(
        new ReadableStream<Uint8Array>({
            start(controller) {
                controller.enqueue(new Uint8Array([1, 2]))
                abort.signal.addEventListener(
                    'abort',
                    () => controller.error(abort.signal.reason),
                    { once: true },
                )
            },
        }),
    )
    const pending = readStream(stream)
    expect(stream.locked).toBe(true)
    abort.abort(reason)
    await expect(pending).rejects.toBe(reason)
    expect(stream.locked).toBe(false)
})
