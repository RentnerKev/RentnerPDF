import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { join } from 'node:path'
import type { PackageIndexEntry } from '../release/Types/packages.types.ts'

// Minimal read-only npm registry for consumer tests. It serves only the staged
// RentnerPDF packages from packages/index.json, so npm, pnpm, Yarn and Bun can
// resolve optional platform dependencies exactly as from the public registry.

export interface LocalRegistry {
    url: string
    close(): Promise<void>
}

interface Tarball {
    bytes: Buffer
    integrity: string
    shasum: string
}

export function readTarballs(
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

export function packument(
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

export async function startLocalRegistry(
    entries: readonly PackageIndexEntry[],
    tarballDirectory: string,
): Promise<LocalRegistry> {
    const tarballs = readTarballs(entries, tarballDirectory)
    let baseUrl = ''
    const server = createServer((request, response) => {
        const path = decodeURIComponent(
            new URL(request.url ?? '/', 'http://localhost').pathname,
        )
        if (request.method !== 'GET' && request.method !== 'HEAD') {
            response.writeHead(405).end()
            return
        }
        if (path.startsWith('/-/tarballs/')) {
            const tarball = tarballs.get(path.slice('/-/tarballs/'.length))
            if (!tarball) {
                response.writeHead(404).end()
                return
            }
            response
                .writeHead(200, {
                    'content-type': 'application/octet-stream',
                    'content-length': tarball.bytes.length,
                })
                .end(tarball.bytes)
            return
        }
        const document = packument(entries, tarballs, path.slice(1), baseUrl)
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
        close: () =>
            new Promise<void>((resolveClose, rejectClose) =>
                server.close((error) =>
                    error ? rejectClose(error) : resolveClose(),
                ),
            ),
    }
}
