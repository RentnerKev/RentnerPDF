import { afterAll, beforeAll, expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    startLocalRegistry,
    type LocalRegistry,
} from '../../scripts/ci/local-registry.ts'

interface VersionDocument {
    main: string
    dist: { integrity: string; shasum: string; tarball: string }
}

const directory = mkdtempSync(join(tmpdir(), 'rentnerpdf-registry-'))
const bytes = Buffer.from('tarball bytes')
const entry = {
    name: '@rentnerkev/pdf',
    version: '1.2.3',
    file: 'rentnerkev-pdf-1.2.3.tgz',
    manifest: {
        name: '@rentnerkev/pdf',
        version: '1.2.3',
        main: 'dist/index.js',
    },
}
let registry: LocalRegistry

beforeAll(async () => {
    writeFileSync(join(directory, entry.file), bytes)
    registry = await startLocalRegistry([entry], directory)
})

afterAll(async () => {
    await registry.close()
    rmSync(directory, { recursive: true, force: true })
})

test('serves packuments for encoded and plain scoped names', async () => {
    const paths = [
        '/@rentnerkev%2fpdf',
        '/@rentnerkev%2Fpdf',
        '/@rentnerkev/pdf',
    ]
    const responses = await Promise.all(
        paths.map((path) => fetch(`${registry.url}${path}`)),
    )
    const documents = await Promise.all(
        responses.map(async (response) => {
            expect(response.status).toBe(200)
            return response.json()
        }),
    )
    for (const json of documents) {
        const document = json as {
            'dist-tags': { latest: string }
            time: Record<string, string>
            versions: Record<string, VersionDocument>
        }
        expect(document['dist-tags'].latest).toBe('1.2.3')
        expect(document.time).toHaveProperty(['1.2.3'])
        const version = document.versions['1.2.3']!
        expect(version.main).toBe('dist/index.js')
        expect(version.dist.integrity).toBe(
            `sha512-${createHash('sha512').update(bytes).digest('base64')}`,
        )
        expect(version.dist.shasum).toBe(
            createHash('sha1').update(bytes).digest('hex'),
        )
        expect(version.dist.tarball).toBe(
            `${registry.url}/-/tarballs/${entry.file}`,
        )
    }
})

test('serves only indexed tarballs and read requests', async () => {
    const tarball = await fetch(`${registry.url}/-/tarballs/${entry.file}`)
    expect(Buffer.from(await tarball.arrayBuffer())).toEqual(bytes)
    const missing = await Promise.all(
        [
            '/-/tarballs/..%2F..%2Fpackage.json',
            '/-/tarballs/missing.tgz',
            '/left-pad',
        ].map((path) => fetch(`${registry.url}${path}`)),
    )
    for (const response of missing) expect(response.status).toBe(404)
    const write = await fetch(`${registry.url}/@rentnerkev/pdf`, {
        method: 'PUT',
    })
    expect(write.status).toBe(405)
})

test('relays packages it does not stage to an upstream registry', async () => {
    const requested: string[] = []
    const upstream = createServer((request, response) => {
        requested.push(`${request.url} ${request.headers.accept}`)
        if (request.url === '/@rentnerkev%2ftable')
            response
                .writeHead(200, { 'content-type': 'application/json' })
                .end('{"name":"@rentnerkev/table"}')
        else response.writeHead(404).end()
    })
    await new Promise<void>((done) => upstream.listen(0, '127.0.0.1', done))
    const { port } = upstream.address() as AddressInfo
    const relaying = await startLocalRegistry(
        [entry],
        directory,
        `http://127.0.0.1:${port}/`,
    )
    try {
        const relayed = await fetch(`${relaying.url}/@rentnerkev%2ftable`, {
            headers: { accept: 'application/vnd.npm.install-v1+json' },
        })
        expect(relayed.status).toBe(200)
        expect(await relayed.json()).toEqual({ name: '@rentnerkev/table' })
        expect((await fetch(`${relaying.url}/left-pad`)).status).toBe(404)
        const staged = await fetch(`${relaying.url}/@rentnerkev/pdf`)
        expect(((await staged.json()) as { name: string }).name).toBe(
            '@rentnerkev/pdf',
        )
        expect(requested).toEqual([
            '/@rentnerkev%2ftable application/vnd.npm.install-v1+json',
            '/left-pad */*',
        ])
    } finally {
        await relaying.close()
        await new Promise((done) => upstream.close(done))
    }
})
