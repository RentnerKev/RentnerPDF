import { realpathSync, statSync } from 'node:fs'
import { extname, isAbsolute, relative, resolve, sep } from 'node:path'
import { transpileDocument } from './transpile.ts'
import type { ServeOptions } from './Types/playground.ts'

const MAX_SOURCE_BYTES = 1024 * 1024
const hostname = '127.0.0.1'
const localHostHeader = /^(127\.0\.0\.1|localhost)(:[0-9]+)?$/i
const sourceMediaType =
    /^text\/plain(?:\s*;\s*charset\s*=\s*(?:"utf-8"|utf-8))?$/i

const sourceTypes: Readonly<Record<string, string>> = {
    '.ts': 'text/plain; charset=utf-8',
    '.tsx': 'text/plain; charset=utf-8',
}

const json = (body: unknown, status = 200): Response =>
    Response.json(body, { status })

const within = (dir: string, file: string): boolean => {
    const path = relative(dir, file)
    return (
        path !== '' &&
        path !== '..' &&
        !path.startsWith(`..${sep}`) &&
        !isAbsolute(path)
    )
}

/** Resolves files beneath the canonical root even when the path follows links. */
function fileFor(dir: string, pathname: string): string | undefined {
    try {
        const decoded = decodeURIComponent(pathname)
        if (
            !decoded.startsWith('/') ||
            decoded.includes('\0') ||
            decoded.includes('\\') ||
            (sep === '\\' && decoded.includes(':'))
        ) {
            return undefined
        }
        const path = resolve(
            dir,
            `.${decoded === '/' ? '/index.html' : decoded}`,
        )
        if (!within(dir, path)) return undefined
        const canonical = realpathSync(path)
        return within(dir, canonical) && statSync(canonical).isFile()
            ? canonical
            : undefined
    } catch {
        return undefined
    }
}

function requestOrigin(request: Request, port: number): string | undefined {
    const host = request.headers.get('host')
    if (host === null || !localHostHeader.test(host)) return undefined
    try {
        const url = new URL(`http://${host}`)
        return Number(url.port || 80) === port ? url.origin : undefined
    } catch {
        return undefined
    }
}

async function handleTranspile(request: Request): Promise<Response> {
    const type = request.headers.get('content-type')
    if (type === null || !sourceMediaType.test(type)) {
        return json({ error: 'Use text/plain with UTF-8 source.' }, 415)
    }
    const length = request.headers.get('content-length')
    if (length !== null && !/^\d+$/.test(length)) {
        return json({ error: 'Invalid content length.' }, 400)
    }

    const tooLarge = () =>
        json({ error: 'The source is larger than 1 MiB.' }, 413)
    if (Number(length) > MAX_SOURCE_BYTES) return tooLarge()
    const reader = request.body?.getReader()
    if (reader === undefined) return json(transpileDocument(''))
    const decoder = new TextDecoder('utf-8', { fatal: true })
    const parts: string[] = []
    let bytes = 0
    try {
        while (true) {
            // oxlint-disable-next-line no-await-in-loop -- count each streamed chunk before reading the next
            const { done, value } = await reader.read()
            if (done) break
            bytes += value.byteLength
            if (bytes > MAX_SOURCE_BYTES) {
                void reader.cancel().catch(() => undefined)
                return tooLarge()
            }
            parts.push(decoder.decode(value, { stream: true }))
        }
        parts.push(decoder.decode())
    } catch {
        void reader.cancel().catch(() => undefined)
        return json({ error: 'The source must be valid UTF-8.' }, 400)
    } finally {
        reader.releaseLock()
    }
    return json(transpileDocument(parts.join('')))
}

/**
 * Serves the built playground on 127.0.0.1 only: its static files and
 * `POST /api/transpile`, which turns the editor's TSX into a module.
 */
export function servePlayground({ dir, port }: ServeOptions) {
    const root = realpathSync(resolve(dir))
    const server = Bun.serve({
        hostname,
        port,
        maxRequestBodySize: MAX_SOURCE_BYTES,
        fetch: async (request): Promise<Response> => {
            const origin = requestOrigin(request, server.port ?? port)
            if (origin === undefined) {
                return new Response('Host is not allowed', { status: 403 })
            }
            const { pathname } = new URL(request.url)
            if (pathname === '/api/transpile') {
                if (request.method !== 'POST') {
                    return json({ error: 'Use POST.' }, 405)
                }
                const claimedOrigin = request.headers.get('origin')
                if (claimedOrigin !== null && claimedOrigin !== origin) {
                    return json(
                        { error: 'Cross-origin requests are not allowed.' },
                        403,
                    )
                }
                return handleTranspile(request)
            }
            if (request.method !== 'GET' && request.method !== 'HEAD') {
                return new Response('Method not allowed', { status: 405 })
            }
            const path = fileFor(root, pathname)
            if (path === undefined) {
                return new Response('Not found', { status: 404 })
            }
            const file = Bun.file(path)
            const type = sourceTypes[extname(path)] ?? file.type
            return new Response(file, {
                headers: { 'content-type': type, 'cache-control': 'no-store' },
            })
        },
    })
    return server
}
