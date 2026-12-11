import { expect, test } from 'bun:test'
import { execFileSync } from 'node:child_process'
import {
    mkdirSync,
    mkdtempSync,
    rmSync,
    symlinkSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    readAssetLicense,
    readLicenseFiles,
} from '../../scripts/release/engine-notices.ts'

test('reads workspace license symlinks from a Cargo Git checkout on any host', () => {
    const checkout = mkdtempSync(join(tmpdir(), 'rentnerpdf-git-licenses-'))
    try {
        const git = (args: string[], input?: string) =>
            execFileSync('git', args, {
                cwd: checkout,
                encoding: 'utf8',
                input,
            }).trim()
        git(['init', '--quiet'])
        const directory = join(checkout, 'crates', 'sample')
        mkdirSync(directory, { recursive: true })
        const link = join(directory, 'LICENSE-MIT')
        const target = '../../LICENSE-MIT'
        const text = 'MIT License\n\nCopyright (c) Sample contributors\n'
        writeFileSync(join(checkout, 'LICENSE-MIT'), text)
        const setLink = (path: string) => {
            const blob = git(['hash-object', '-w', '--stdin'], path)
            git([
                'update-index',
                '--add',
                '--cacheinfo',
                `120000,${blob},crates/sample/LICENSE-MIT`,
            ])
        }
        setLink(target)
        // Git's core.symlinks=false checkout stores the target as a plain file.
        writeFileSync(link, target)
        const crate = {
            id: 'git+https://example.com/sample#0.1.0',
            source: 'git+https://example.com/sample#aabbcc',
            name: 'sample',
            version: '0.1.0',
            manifest_path: join(directory, 'Cargo.toml'),
            license: 'MIT',
            license_file: null,
        }
        expect(readLicenseFiles(crate)).toEqual([['LICENSE-MIT', text]])
        if (process.platform !== 'win32') {
            rmSync(link)
            symlinkSync(target, link)
            expect(readLicenseFiles(crate)).toEqual([['LICENSE-MIT', text]])
        }

        setLink('../../../outside')
        expect(() => readLicenseFiles(crate)).toThrow(
            'outside the Cargo source checkout',
        )
    } finally {
        rmSync(checkout, { recursive: true, force: true })
    }
})

test('reads the license of data that a workspace crate embeds', () => {
    const workspace = mkdtempSync(join(tmpdir(), 'rentnerpdf-asset-licenses-'))
    try {
        const directory = join(workspace, 'crates', 'sample')
        mkdirSync(join(directory, 'icc'), { recursive: true })
        const text = 'Profile license\n'
        writeFileSync(join(directory, 'icc', 'LICENSE'), text)
        const crate = {
            id: 'path+file:///sample#0.1.0',
            source: null,
            name: 'sample',
            version: '0.1.0',
            manifest_path: join(directory, 'Cargo.toml'),
            license: 'MIT',
            license_file: null,
        }
        expect(readAssetLicense(crate, { file: 'icc/LICENSE' })).toEqual([
            'icc/LICENSE',
            text,
        ])

        writeFileSync(
            join(directory, 'icc', 'glyphlist.txt'),
            '# Glyph list license\n# Name: AGL\nA;0041\n',
        )
        expect(
            readAssetLicense(crate, {
                file: 'icc/glyphlist.txt',
                glyphListHeader: true,
            }),
        ).toEqual(['icc/glyphlist.txt', 'Glyph list license'])
        writeFileSync(join(directory, 'icc', 'LICENSE'), ' \n')
        expect(() => readAssetLicense(crate, { file: 'icc/LICENSE' })).toThrow(
            'Empty license text',
        )
    } finally {
        rmSync(workspace, { recursive: true, force: true })
    }
})
