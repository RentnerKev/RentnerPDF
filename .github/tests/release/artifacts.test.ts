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
    layoutTarget,
    viewerTarget,
    wasmTarget,
} from '../../../scripts/engine-inputs.ts'
import {
    inspectReleaseArtifacts,
    verifyReleaseArtifacts,
} from '../../scripts/release/artifacts.ts'
import {
    releasePackageManifest,
    nativePackageManifest,
    nativeTarget,
    thirdPartyNoticesFile,
    validRootManifest,
} from '../../scripts/release/packages.ts'

test('requires public exports, fonts, bindings and every bundled engine and rejects changes after testing', async () => {
    const manifest = JSON.parse(readFileSync('package.json', 'utf8')) as Record<
        string,
        unknown
    >
    assert.ok(validRootManifest(manifest))
    const commit = 'a'.repeat(40)
    const directory = mkdtempSync(join(tmpdir(), 'rentnerpdf-release-'))
    const tarballs = join(directory, 'tarballs')
    const indexPath = join(directory, 'index.json')
    try {
        mkdirSync(tarballs)
        const expected = releasePackageManifest(manifest)
        const { name, version } = manifest
        const file = `rentnerkev-pdf-${version}.tgz`
        const index = [{ name, version, file, manifest: expected }]
        const bundle = join(tarballs, file)
        const files = [
            'README.md',
            'banner.svg',
            'docs/usage.md',
            'LICENSE',
            thirdPartyNoticesFile,
            'dist/index.js',
            'dist/index.d.ts',
            'dist/jsx-runtime.js',
            'dist/jsx-runtime.d.ts',
            'dist/jsx-dev-runtime.js',
            'dist/jsx-dev-runtime.d.ts',
            'dist/react.js',
            'dist/react.d.ts',
            'dist/viewer.js',
            'dist/viewer.d.ts',
            'dist/viewer/core.js',
            'dist/viewer/core.d.ts',
            'dist/signing.js',
            'dist/signing.d.ts',
            'dist/node.js',
            'dist/node.d.ts',
            'dist/tailwind-merge.js',
            'dist/tailwind-merge.d.ts',
            'dist/tailwind.css',
            'dist/vite.js',
            'dist/vite.d.ts',
            'dist/worker.js',
            'dist/worker.d.ts',
            'dist/workerd.js',
            'dist/ai.js',
            'dist/ai.d.ts',
            'dist/fonts/NotoSans-Regular.ttf',
            'dist/fonts/NotoSans-Italic.ttf',
            'dist/fonts/NotoSans-Bold.ttf',
            'dist/fonts/NotoSans-BoldItalic.ttf',
            'dist/fonts/OFL.txt',
            'dist/fonts/sources.json',
            'dist/fonts/standard/FoxitSans.pfb',
            'dist/fonts/standard/FoxitSansBold.pfb',
            'dist/fonts/standard/FoxitSansItalic.pfb',
            'dist/fonts/standard/FoxitSansBoldItalic.pfb',
            'dist/fonts/standard/FoxitFixed.pfb',
            'dist/fonts/standard/FoxitFixedBold.pfb',
            'dist/fonts/standard/FoxitFixedItalic.pfb',
            'dist/fonts/standard/FoxitFixedBoldItalic.pfb',
            'dist/fonts/standard/FoxitSerif.pfb',
            'dist/fonts/standard/FoxitSerifBold.pfb',
            'dist/fonts/standard/FoxitSerifItalic.pfb',
            'dist/fonts/standard/FoxitSerifBoldItalic.pfb',
            'dist/fonts/standard/FoxitSymbol.pfb',
            'dist/fonts/standard/FoxitDingbats.pfb',
            'dist/fonts/standard/LICENSE_FOXIT',
            'dist/fonts/standard/sources.json',
            'dist/native/binding.generated.d.ts',
            'dist/wasm/pkg/rentnerpdf_wasm.js',
            'dist/wasm/pkg/rentnerpdf_wasm_bg.wasm',
            'dist/wasm/pkg/rentnerpdf_viewer.js',
            'dist/wasm/pkg/rentnerpdf_viewer.wasm',
            'dist/wasm/pkg/rentnerpdf_viewer_layout.wasm',
        ]
        const contents = Object.fromEntries(
            files.map((path) => [`package/${path}`, 'fixture']),
        )
        const noticePath = `package/${thirdPartyNoticesFile}`
        const manual = readFileSync(thirdPartyNoticesFile, 'utf8')
        const noticesFor = (target: string, profile: string) =>
            [
                manual,
                '## Packaged engines',
                '',
                `| \`${target}\` | \`${profile}\` |`,
                ...(target === wasmTarget
                    ? [viewerTarget, layoutTarget].map(
                          (variant) => `| \`${variant}\` | \`${profile}\` |`,
                      )
                    : []),
                '',
                '### ICC profile license',
                '',
                ...readFileSync('core/assets/icc/LICENSE', 'utf8')
                    .replaceAll('\r\n', '\n')
                    .trimEnd()
                    .split('\n')
                    .map((line) => (line ? `    ${line}` : '')),
            ].join('\n')
        const notices = noticesFor(wasmTarget, 'wasm-release')
        contents[noticePath] = notices
        contents['package/LICENSE'] = readFileSync('LICENSE', 'utf8')
        contents['package/package.json'] = JSON.stringify(expected)
        const platforms = await Promise.all(
            manifest.native.targets.map(async (triple) => {
                const platform = nativePackageManifest(
                    manifest,
                    nativeTarget(triple),
                )
                const filename = `${platform.name.slice(1).replace('/', '-')}-${version}.tgz`
                const platformContents = {
                    'package/package.json': JSON.stringify(platform),
                    'package/LICENSE': contents['package/LICENSE']!,
                    [noticePath]: noticesFor(triple, 'release'),
                    [`package/${platform.main}`]: 'native engine',
                }
                await Bun.Archive.write(
                    join(tarballs, filename),
                    platformContents,
                    { compress: 'gzip' },
                )
                return {
                    entry: {
                        name: platform.name,
                        version,
                        file: filename,
                        manifest: platform,
                    },
                    contents: platformContents,
                }
            }),
        )
        index.push(...platforms.map(({ entry }) => entry))
        writeFileSync(indexPath, JSON.stringify(index.slice(0, -1)))
        expect(() =>
            inspectReleaseArtifacts(directory, commit, manifest),
        ).toThrow('all six native tarballs')
        writeFileSync(indexPath, JSON.stringify(index))
        for (const missing of [
            'dist/jsx-runtime.js',
            'dist/workerd.js',
            'dist/react.d.ts',
            'dist/viewer.js',
            'dist/viewer.d.ts',
            'dist/viewer/core.js',
            'dist/viewer/core.d.ts',
            'dist/signing.js',
            'dist/signing.d.ts',
            'dist/tailwind.css',
            'dist/fonts/NotoSans-BoldItalic.ttf',
            'dist/fonts/standard/FoxitSans.pfb',
            'dist/native/binding.generated.d.ts',
            'dist/wasm/pkg/rentnerpdf_wasm.js',
            'dist/wasm/pkg/rentnerpdf_wasm_bg.wasm',
            'dist/wasm/pkg/rentnerpdf_viewer.js',
            'dist/wasm/pkg/rentnerpdf_viewer.wasm',
            'dist/wasm/pkg/rentnerpdf_viewer_layout.wasm',
            thirdPartyNoticesFile,
        ]) {
            const { [`package/${missing}`]: _missing, ...incomplete } = contents
            // eslint-disable-next-line no-await-in-loop -- test each incomplete version of the same bundle
            await Bun.Archive.write(bundle, incomplete, { compress: 'gzip' })
            expect(() =>
                inspectReleaseArtifacts(directory, commit, manifest),
            ).toThrow(`Missing release package file ${missing}`)
        }
        await Bun.Archive.write(
            bundle,
            { ...contents, [noticePath]: manual },
            { compress: 'gzip' },
        )
        expect(() =>
            inspectReleaseArtifacts(directory, commit, manifest),
        ).toThrow('Missing manual or generated third-party notices')
        await Bun.Archive.write(
            bundle,
            {
                ...contents,
                [noticePath]: notices.replace(
                    `| \`${wasmTarget}\` | \`wasm-release\` |`,
                    '',
                ),
            },
            { compress: 'gzip' },
        )
        expect(() =>
            inspectReleaseArtifacts(directory, commit, manifest),
        ).toThrow(`Missing packaged third-party notices for ${wasmTarget}`)

        await Bun.Archive.write(bundle, contents, { compress: 'gzip' })
        await Bun.Archive.write(
            bundle,
            { ...contents, 'package/dist/native/extra.node': 'unexpected' },
            { compress: 'gzip' },
        )
        expect(() =>
            inspectReleaseArtifacts(directory, commit, manifest),
        ).toThrow('Unexpected files')
        await Bun.Archive.write(bundle, contents, { compress: 'gzip' })
        const firstPlatform = platforms[0]!
        const platformPath = join(tarballs, firstPlatform.entry.file)
        const {
            [`package/${firstPlatform.entry.manifest.main}`]: _binary,
            ...withoutBinary
        } = firstPlatform.contents
        await Bun.Archive.write(platformPath, withoutBinary, {
            compress: 'gzip',
        })
        expect(() =>
            inspectReleaseArtifacts(directory, commit, manifest),
        ).toThrow('Missing release package file')
        await Bun.Archive.write(
            platformPath,
            { ...firstPlatform.contents, 'package/dist/index.js': 'extra' },
            { compress: 'gzip' },
        )
        expect(() =>
            inspectReleaseArtifacts(directory, commit, manifest),
        ).toThrow('Unexpected files')
        await Bun.Archive.write(platformPath, firstPlatform.contents, {
            compress: 'gzip',
        })
        const { receipt } = inspectReleaseArtifacts(directory, commit, manifest)
        writeFileSync(
            join(directory, 'verification.json'),
            JSON.stringify(receipt),
        )
        const artifacts = verifyReleaseArtifacts(directory, commit, manifest)
        const [verified] = artifacts
        expect(artifacts).toHaveLength(7)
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
}, 30_000)
