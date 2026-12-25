import { realpathSync, statSync } from 'node:fs'
import { extname, isAbsolute, relative, resolve, sep } from 'node:path'
import type { Server } from 'bun'
import type { AppFiles, ServeOptions } from './Types/playground.types.ts'

const hostname = '127.0.0.1'
const localHostHeader = /^(127\.0\.0\.1|localhost)(:[0-9]+)?$/i

const sourceTypes: Readonly<Record<string, string>> = {
    '.ts': 'text/plain; charset=utf-8',
    '.tsx': 'text/plain; charset=utf-8',
}

const noStore = { 'cache-control': 'no-store' }

function json(body: unknown, status = 200): Response {
    return Response.json(body, { status, headers: noStore })
}

function notFound(): Response {
    return new Response('Not found', { status: 404 })
}

function within(dir: string, file: string): boolean {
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

function isLocalHost(request: Request, port: number): boolean {
    const host = request.headers.get('host')
    if (host === null || !localHostHeader.test(host)) return false
    try {
        return Number(new URL(`http://${host}`).port || 80) === port
    } catch {
        return false
    }
}

/**
 * The API answers the playground's own page only: browsers mark requests
 * from other sites (`Sec-Fetch-Site`), which could otherwise load the app
 * files as classic scripts or open the event stream.
 */
function fromOwnPage(request: Request): boolean {
    const site = request.headers.get('sec-fetch-site')
    return site === null || site === 'same-origin' || site === 'none'
}

// /api/app-files/<id>, /api/app-files/<id>/source, /api/app-files/<id>/<version>/<name>
const appFileRoute =
    /^\/api\/app-files\/([a-z0-9-]+)(?:\/(source)|\/(\d+)\/([\w.-]+))?$/

async function handleAppFiles(
    appFiles: AppFiles | undefined,
    url: URL,
): Promise<Response> {
    if (url.pathname === '/api/app-files') return json(appFiles?.list() ?? [])
    const match = appFileRoute.exec(url.pathname)
    if (match === null || appFiles === undefined) return notFound()
    const [, id = '', source, version, name] = match
    if (source !== undefined) {
        const path = await appFiles.sourcePath(
            id,
            url.searchParams.get('file') ?? '',
        )
        return path === undefined
            ? notFound()
            : new Response(Bun.file(path), {
                  headers: {
                      'content-type': 'text/plain; charset=utf-8',
                      ...noStore,
                  },
              })
    }
    if (version !== undefined && name !== undefined) {
        const artifact = await appFiles.artifact(id, Number(version), name)
        return artifact === undefined
            ? notFound()
            : new Response(artifact, {
                  headers: {
                      'content-type': artifact.type,
                      // A new build gets a new URL.
                      'cache-control': 'private, max-age=31536000, immutable',
                  },
              })
    }
    const build = await appFiles.build(id)
    return build === undefined ? notFound() : json(build)
}

/**
 * Serves the built playground on 127.0.0.1 only. With `dev`, it also
 * answers the development API: `GET /api/events` (server-sent events
 * after rebuilds) and `GET /api/app-files…` (the previewed app files).
 */
export function servePlayground({
    dir,
    port,
    dev,
}: ServeOptions): Server<undefined> {
    const root = realpathSync(resolve(dir))
    const server: Server<undefined> = Bun.serve({
        hostname,
        port,
        fetch: async (request): Promise<Response> => {
            if (!isLocalHost(request, server.port ?? port)) {
                return new Response('Host is not allowed', { status: 403 })
            }
            if (request.method !== 'GET' && request.method !== 'HEAD') {
                return new Response('Method not allowed', { status: 405 })
            }
            const url = new URL(request.url)
            if (dev !== undefined && url.pathname.startsWith('/api/')) {
                if (!fromOwnPage(request)) {
                    return json(
                        { error: 'Cross-site requests are not allowed.' },
                        403,
                    )
                }
                if (url.pathname === '/api/events') {
                    // The stream stays open; Bun would close it when idle.
                    server.timeout(request, 0)
                    return dev.events.response(request.signal)
                }
                return handleAppFiles(dev.appFiles, url)
            }
            const path = fileFor(root, url.pathname)
            if (path === undefined) return notFound()
            const file = Bun.file(path)
            const type = sourceTypes[extname(path)] ?? file.type
            return new Response(file, {
                headers: { 'content-type': type, ...noStore },
            })
        },
    })
    return server
}
