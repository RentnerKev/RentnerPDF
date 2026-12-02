import { expect, test } from 'bun:test'
import {
    mkdtempSync,
    mkdirSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    inspectReleaseArtifacts,
    verifyReleaseArtifacts,
} from '../../scripts/release/artifacts.ts'
import { releasePackageManifests } from '../../scripts/release/packages.ts'

test('verifies the eight tarballs in publication order and rejects changes after testing', async () => {
    const manifest = JSON.parse(readFileSync('package.json', 'utf8')) as Record<
        string,
        unknown
    >
    const commit = 'a'.repeat(40)
    const directory = mkdtempSync(join(tmpdir(), 'rentnerpdf-release-'))
    const tarballs = join(directory, 'tarballs')
    const indexPath = join(directory, 'index.json')
    try {
        mkdirSync(tarballs)
        const index = await Promise.all(
            releasePackageManifests(manifest).map(async (expected) => {
                const name = String(expected.name)
                const version = String(expected.version)
                const file = `${name.replace('@', '').replace('/', '-')}-${version}.tgz`
                const files = (expected.files as string[]).map((path) =>
                    path === 'dist' ? 'dist/index.js' : path,
                )
                const contents = Object.fromEntries(
                    files.map((path) => [`package/${path}`, 'fixture']),
                )
                contents['package/package.json'] = JSON.stringify(expected)
                await Bun.Archive.write(join(tarballs, file), contents, {
                    compress: 'gzip',
                })
                return { name, version, file, manifest: expected }
            }),
        )
        writeFileSync(indexPath, JSON.stringify(index))
        const { receipt } = inspectReleaseArtifacts(directory, commit, manifest)
        writeFileSync(
            join(directory, 'verification.json'),
            JSON.stringify(receipt),
        )
        const verified = verifyReleaseArtifacts(directory, commit, manifest)
        expect(verified).toHaveLength(8)
        expect(verified.at(-2)?.name).toBe('@rentnerkev/pdf-wasm')
        expect(verified.at(-1)?.name).toBe('@rentnerkev/pdf')
        expect(() =>
            verifyReleaseArtifacts(directory, 'b'.repeat(40), manifest),
        ).toThrow('integrity')

        writeFileSync(indexPath, JSON.stringify(index, null, 2))
        expect(() =>
            verifyReleaseArtifacts(directory, commit, manifest),
        ).toThrow('integrity')
        writeFileSync(indexPath, JSON.stringify(index))

        const tarball = verified[0].tarball
        // A trailing gzip member changes the content hash without changing the manifest.
        const trailingData = await new Bun.Archive(
            {},
            { compress: 'gzip' },
        ).bytes()
        writeFileSync(
            tarball,
            Buffer.concat([readFileSync(tarball), trailingData]),
        )
        expect(() =>
            verifyReleaseArtifacts(directory, commit, manifest),
        ).toThrow('integrity')
    } finally {
        rmSync(directory, { recursive: true, force: true })
    }
})
