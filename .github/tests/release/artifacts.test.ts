import { expect, test } from 'bun:test'
import assert from 'node:assert/strict'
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
import { releasePackageManifest } from '../../scripts/release/packages.ts'

test('requires every bundled engine in the single tarball and rejects changes after testing', async () => {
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
        const expected = releasePackageManifest(manifest)
        const name = String(expected.name)
        const version = String(expected.version)
        const file = `rentnerkev-pdf-${version}.tgz`
        const index = [{ name, version, file, manifest: expected }]
        const bundle = join(tarballs, file)
        const wasm = 'package/dist/wasm/pkg/rentnerpdf_wasm_bg.wasm'
        const files = [
            'README.md',
            'docs/usage.md',
            'LICENSE',
            'THIRD_PARTY_NOTICES.md',
            'dist/index.js',
            'dist/native/rentnerpdf.win32-x64-msvc.node',
            'dist/native/rentnerpdf.win32-arm64-msvc.node',
            'dist/native/rentnerpdf.linux-x64-gnu.node',
            'dist/native/rentnerpdf.linux-x64-musl.node',
            'dist/native/rentnerpdf.linux-arm64-gnu.node',
            'dist/native/rentnerpdf.linux-arm64-musl.node',
            'dist/wasm/pkg/rentnerpdf_wasm.js',
            'dist/wasm/pkg/rentnerpdf_wasm.d.ts',
            'dist/wasm/pkg/rentnerpdf_wasm_bg.wasm.d.ts',
        ]
        const contents = Object.fromEntries(
            files.map((path) => [`package/${path}`, 'fixture']),
        )
        contents['package/package.json'] = JSON.stringify(expected)
        writeFileSync(indexPath, JSON.stringify(index))
        await Bun.Archive.write(bundle, contents, { compress: 'gzip' })
        expect(() =>
            inspectReleaseArtifacts(directory, commit, manifest),
        ).toThrow(
            'Missing release package file dist/wasm/pkg/rentnerpdf_wasm_bg.wasm',
        )
        await Bun.Archive.write(
            bundle,
            { ...contents, [wasm]: 'fixture' },
            {
                compress: 'gzip',
            },
        )
        const { receipt } = inspectReleaseArtifacts(directory, commit, manifest)
        writeFileSync(
            join(directory, 'verification.json'),
            JSON.stringify(receipt),
        )
        const artifacts = verifyReleaseArtifacts(directory, commit, manifest)
        const [verified] = artifacts
        expect(artifacts).toHaveLength(1)
        assert.ok(verified)
        expect(verified.name).toBe('@rentnerkev/pdf')
        expect(() =>
            verifyReleaseArtifacts(directory, 'b'.repeat(40), manifest),
        ).toThrow('integrity')

        writeFileSync(indexPath, JSON.stringify(index, null, 2))
        expect(() =>
            verifyReleaseArtifacts(directory, commit, manifest),
        ).toThrow('integrity')
        writeFileSync(indexPath, JSON.stringify(index))

        const tarball = verified.tarball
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
