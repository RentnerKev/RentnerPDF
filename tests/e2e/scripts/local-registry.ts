import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { join } from 'node:path'
import { releasePackageNames } from '../../../scripts/package-targets.ts'
import type { PackageIndexEntry } from '../../../scripts/Types/package-targets.types.ts'

// Minimal read-only npm registry for consumer tests. It serves the staged
// RentnerPDF packages from packages/index.json, so npm, pnpm, Yarn and Bun can
// install the exact package used by the platform and framework tests.
// With a relay, it passes the metadata of every other package on, for
// projects that already use other packages of the scope; tarball URLs in
// those documents still point at the public registry.

export interface LocalRegistry {
    url: string
    /** Successful tarball GETs, in request order. Metadata reads are separate. */
    downloads: readonly string[]
    close(): Promise<void>
}

interface Tarball {
    bytes: Buffer
    integrity: string
    shasum: string
}

function readTarballs(
    entries: readonly PackageIndexEntry[],
    directory: string,
): Map<string, Tarball> {
    return new Map(
        entries.map((entry) => {
            const bytes = readFileSync(join(directory, entry.file))
            return [
                entry.file,
                {
                    bytes,
                    integrity: `sha512-${createHash('sha512').update(bytes).digest('base64')}`,
                    shasum: createHash('sha1').update(bytes).digest('hex'),
                },
            ]
        }),
    )
}

function packument(
    entries: readonly PackageIndexEntry[],
    tarballs: ReadonlyMap<string, Tarball>,
    name: string,
    baseUrl: string,
): Record<string, unknown> | undefined {
    const versions = entries.filter((entry) => entry.name === name)
    const latest = versions.at(-1)
    if (!latest) return undefined
    const published = new Date(0).toISOString()
    return {
        name,
        'dist-tags': { latest: latest.version },
        // Release-age gates (pnpm, Yarn, Bun) read publish times; staged
        // packages are trusted local builds, so report an old timestamp.
        time: Object.fromEntries([
            ['created', published],
            ['modified', published],
            ...versions.map((entry) => [entry.version, published]),
        ]),
        versions: Object.fromEntries(
            versions.map((entry) => {
                const tarball = tarballs.get(entry.file)!
                return [
                    entry.version,
                    {
                        ...entry.manifest,
                        _id: `${name}@${entry.version}`,
                        dist: {
                            tarball: `${baseUrl}/-/tarballs/${encodeURIComponent(entry.file)}`,
                            integrity: tarball.integrity,
                            shasum: tarball.shasum,
                        },
                    },
                ]
            }),
        ),
    }
}

/** Fetches a package's metadata from elsewhere; `accept` is the client's header. */
type Relay = (name: string, accept: string) => Promise<Response>

/** A valid npm package name, optionally scoped (lowercase, no path tricks). */
export function isPackageName(name: string): boolean {
    return /^(?:@[a-z0-9][a-z0-9._~-]*\/)?[a-z0-9][a-z0-9._~-]*$/.test(name)
}

/** The package's metadata URL on the public npm registry (`@scope%2fname`). */
export function npmMetadataUrl(name: string): string {
    return `https://registry.npmjs.org/${name.replaceAll('/', '%2f')}`
}

/** The relay to the public npm registry, the only upstream it talks to. */
export function npmRelay(name: string, accept: string): Promise<Response> {
    return fetch(npmMetadataUrl(name), { headers: { accept } })
}

async function relayed(
    relay: Relay,
    name: string,
    accept: string | undefined,
): Promise<{ status: number; type: string; body: string }> {
    const response = await relay(name, accept ?? 'application/json')
    return {
        status: response.status,
        type: response.headers.get('content-type') ?? 'application/json',
        body: await response.text(),
    }
}

export async function startLocalRegistry(
    entries: readonly PackageIndexEntry[],
    tarballDirectory: string,
    relay?: Relay,
): Promise<LocalRegistry> {
    const tarballs = readTarballs(entries, tarballDirectory)
    const downloads: string[] = []
    let baseUrl = ''
    const server = createServer((request, response) => {
        let path: string
        try {
            path = decodeURIComponent(
                new URL(request.url ?? '/', 'http://localhost').pathname,
            )
        } catch {
            // A malformed percent escape is a bad request, not a crash.
            response.writeHead(400).end()
            return
        }
        if (request.method !== 'GET' && request.method !== 'HEAD') {
            response.writeHead(405).end()
            return
        }
        if (path.startsWith('/-/tarballs/')) {
            const file = path.slice('/-/tarballs/'.length)
            const tarball = tarballs.get(file)
            if (!tarball) {
                response.writeHead(404).end()
                return
            }
            if (request.method === 'GET') downloads.push(file)
            response
                .writeHead(200, {
                    'content-type': 'application/octet-stream',
                    'content-length': tarball.bytes.length,
                })
                .end(tarball.bytes)
            return
        }
        const name = path.slice(1)
        const document = packument(entries, tarballs, name, baseUrl)
        if (
            !document &&
            relay !== undefined &&
            isPackageName(name) &&
            !releasePackageNames.includes(name)
        ) {
            relayed(relay, name, request.headers.accept).then(
                ({ status, type, body }) =>
                    response
                        .writeHead(status, { 'content-type': type })
                        .end(body),
                () => response.writeHead(502).end(),
            )
            return
        }
        if (!document) {
            response
                .writeHead(404, { 'content-type': 'application/json' })
                .end('{"error":"not_found"}')
            return
        }
        response
            .writeHead(200, { 'content-type': 'application/json' })
            .end(JSON.stringify(document))
    })
    await new Promise<void>((resolveListen) =>
        server.listen(0, '127.0.0.1', resolveListen),
    )
    const { port } = server.address() as AddressInfo
    baseUrl = `http://127.0.0.1:${port}`
    return {
        url: baseUrl,
        downloads,
        close: () =>
            new Promise<void>((resolveClose, rejectClose) =>
                server.close((error) =>
                    error ? rejectClose(error) : resolveClose(),
                ),
            ),
    }
}
