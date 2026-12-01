import { existsSync, statSync } from 'node:fs'
import { resolve, sep } from 'node:path'
import { transpileDocument } from './transpile.ts'
import type { ServeOptions } from './Types/playground.ts'

const MAX_SOURCE_BYTES = 1024 * 1024
const hostname = '127.0.0.1'

const sourceTypes: Readonly<Record<string, string>> = {
    '.ts': 'text/plain; charset=utf-8',
    '.tsx': 'text/plain; charset=utf-8',
}

const json = (body: unknown, status = 200): Response =>
    Response.json(body, { status })

/** The file below `dir` a URL path names, or `undefined` outside of it. */
const fileFor = (dir: string, pathname: string): string | undefined => {
    let decoded: string
    try {
        decoded = decodeURIComponent(pathname)
    } catch {
        return undefined
    }
    const path = resolve(dir, `.${decoded === '/' ? '/index.html' : decoded}`)
    if (path !== dir && !path.startsWith(dir + sep)) return undefined
    return existsSync(path) && statSync(path).isFile() ? path : undefined
}

const localHosts = new Set([hostname, 'localhost'])

async function handleTranspile(request: Request): Promise<Response> {
    // Only the playground page itself: no other sites, no DNS rebinding.
    const url = new URL(request.url)
    const origin = request.headers.get('origin')
    if (
        !localHosts.has(url.hostname) ||
        (origin !== null && origin !== url.origin)
    ) {
        return json({ error: 'Cross-origin requests are not allowed.' }, 403)
    }
    const length = Number(request.headers.get('content-length') ?? '0')
    if (length > MAX_SOURCE_BYTES) {
        return json({ error: 'The source is larger than 1 MiB.' }, 413)
    }
    const source = await request.text()
    if (Buffer.byteLength(source) > MAX_SOURCE_BYTES) {
        return json({ error: 'The source is larger than 1 MiB.' }, 413)
    }
    return json(transpileDocument(source))
}

/**
 * Serves the built playground on 127.0.0.1 only: its static files and
 * `POST /api/transpile`, which turns the editor's TSX into a module.
 */
export function servePlayground({ dir, port }: ServeOptions) {
    const root = resolve(dir)
    return Bun.serve({
        hostname,
        port,
        fetch: async (request): Promise<Response> => {
            const { pathname } = new URL(request.url)
            if (pathname === '/api/transpile') {
                if (request.method !== 'POST') {
                    return json({ error: 'Use POST.' }, 405)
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
            const extension = path.slice(path.lastIndexOf('.'))
            const type = sourceTypes[extension] ?? file.type
            return new Response(file, {
                headers: { 'content-type': type, 'cache-control': 'no-store' },
            })
        },
    })
}
