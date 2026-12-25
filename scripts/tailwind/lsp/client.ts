/**
 * Minimal JSON-RPC client for a language server over stdio
 * (Content-Length framing, server requests answered by a handler).
 */
import type { Subprocess } from 'bun'

import type { RequestHandler, RpcMessage } from './Types/lsp.types.ts'

interface Pending {
    readonly timer: ReturnType<typeof setTimeout>
    readonly resolve: (value: unknown) => void
    readonly reject: (reason: Error) => void
}

const encoder = new TextEncoder()
const decoder = new TextDecoder()
const headerEnd = encoder.encode('\r\n\r\n')

function indexOf(haystack: Uint8Array, needle: Uint8Array): number {
    outer: for (
        let start = 0;
        start <= haystack.length - needle.length;
        start++
    ) {
        for (let offset = 0; offset < needle.length; offset++) {
            if (haystack[start + offset] !== needle[offset]) {
                continue outer
            }
        }
        return start
    }
    return -1
}

export class LspClient {
    private readonly process: Subprocess<'pipe', 'pipe', 'pipe'>
    private readonly pending = new Map<number, Pending>()
    private readonly listeners = new Map<
        string,
        ((params: unknown) => void)[]
    >()
    private buffer: Uint8Array<ArrayBuffer> = new Uint8Array(0)
    private nextId = 1
    readonly stderr: string[] = []

    constructor(
        command: readonly string[],
        cwd: string,
        private readonly onRequest: RequestHandler,
    ) {
        this.process = Bun.spawn([...command], {
            cwd,
            stdin: 'pipe',
            stdout: 'pipe',
            stderr: 'pipe',
        })
        void this.readStdout()
        void this.readStderr()
    }

    request<T>(
        method: string,
        params: unknown,
        timeoutMs = 60_000,
    ): Promise<T> {
        const id = this.nextId++
        const response = new Promise<unknown>((resolve, reject) => {
            const timer = setTimeout(() => {
                if (this.pending.delete(id)) {
                    reject(
                        new Error(`${method} timed out after ${timeoutMs} ms`),
                    )
                }
            }, timeoutMs)
            this.pending.set(id, { timer, resolve, reject })
        })
        this.send({ jsonrpc: '2.0', id, method, params })
        return response as Promise<T>
    }

    notify(method: string, params: unknown): void {
        this.send({ jsonrpc: '2.0', method, params })
    }

    on(method: string, listener: (params: unknown) => void): void {
        this.listeners.set(method, [
            ...(this.listeners.get(method) ?? []),
            listener,
        ])
    }

    async dispose(): Promise<void> {
        try {
            await this.request('shutdown', null, 5_000)
            this.notify('exit', null)
        } catch {
            // The server may already be gone; killing it below is enough.
        }
        this.process.kill()
        await this.process.exited
    }

    private send(message: RpcMessage): void {
        const body = encoder.encode(JSON.stringify(message))
        void this.process.stdin.write(`Content-Length: ${body.length}\r\n\r\n`)
        void this.process.stdin.write(body)
        void this.process.stdin.flush()
    }

    private async readStdout(): Promise<void> {
        for await (const chunk of this.process.stdout) {
            const next = new Uint8Array(this.buffer.length + chunk.length)
            next.set(this.buffer)
            next.set(chunk, this.buffer.length)
            this.buffer = next
            this.drain()
        }
    }

    private async readStderr(): Promise<void> {
        for await (const chunk of this.process.stderr) {
            this.stderr.push(decoder.decode(chunk))
        }
    }

    private drain(): void {
        for (;;) {
            const end = indexOf(this.buffer, headerEnd)
            if (end < 0) {
                return
            }
            const header = decoder.decode(this.buffer.subarray(0, end))
            const length = Number(/Content-Length: (\d+)/i.exec(header)?.[1])
            const start = end + headerEnd.length
            if (
                !Number.isFinite(length) ||
                this.buffer.length < start + length
            ) {
                return
            }
            const body = decoder.decode(
                this.buffer.subarray(start, start + length),
            )
            this.buffer = this.buffer.slice(start + length)
            this.dispatch(JSON.parse(body) as RpcMessage)
        }
    }

    private dispatch(message: RpcMessage): void {
        if (message.method !== undefined && message.id !== undefined) {
            const result =
                this.onRequest(message.method, message.params) ?? null
            this.send({ jsonrpc: '2.0', id: message.id, result })
            return
        }
        if (message.method !== undefined) {
            for (const listener of this.listeners.get(message.method) ?? []) {
                listener(message.params)
            }
            return
        }
        if (typeof message.id !== 'number') {
            return
        }
        const pending = this.pending.get(message.id)
        if (pending === undefined) return
        this.pending.delete(message.id)
        clearTimeout(pending.timer)
        if (message.error) {
            pending.reject(new Error(message.error.message))
        } else {
            pending.resolve(message.result)
        }
    }
}
