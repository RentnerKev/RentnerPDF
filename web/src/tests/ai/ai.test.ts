// `@rentnerkev/pdf/ai` gives local Node.js and Bun tools read-only access to
// the installed package's guides and public declarations. The fixtures copy
// the entry into a package-shaped temporary directory (`dist/ai.ts`), the
// last tests read the compiled package (`dist/`, built by `bun run build`).
import { afterEach, describe, expect, test } from 'bun:test'
import {
    existsSync,
    mkdirSync,
    mkdtempSync,
    readdirSync,
    readFileSync,
    rmSync,
    symlinkSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import packageJson from '../../../../package.json' with { type: 'json' }

type Ai = typeof import('../../ai.ts')

const temporary: string[] = []
afterEach(() => {
    for (const root of temporary.splice(0)) {
        if (
            dirname(resolve(root)) !== resolve(tmpdir()) ||
            !basename(root).startsWith('rentnerpdf-ai-')
        )
            throw new Error('Unexpected fixture directory')
        rmSync(root, { recursive: true, force: true })
    }
})

async function fixture() {
    const root = mkdtempSync(join(tmpdir(), 'rentnerpdf-ai-'))
    temporary.push(root)
    mkdirSync(join(root, 'dist'))
    mkdirSync(join(root, 'docs'))
    const write = (path: string, content: string) =>
        writeFileSync(join(root, path), content)
    write(
        'dist/ai.ts',
        readFileSync(new URL('../../ai.ts', import.meta.url), 'utf8'),
    )
    write(
        'package.json',
        JSON.stringify({
            name: '@rentnerkev/pdf',
            version: '1.2.3',
            description: 'Fixture PDF engine',
            license: 'MIT',
            homepage: 'https://example.invalid',
            repository: { type: 'git', url: 'fixture' },
            peerDependencies: { react: '^19' },
            native: { binaryName: 'excluded' },
            exports: {
                '.': { types: './dist/index.d.ts', import: './dist/index.js' },
                './react': { types: './dist/react.d.ts' },
                './ai': { types: './dist/ai.d.ts', import: './dist/ai.js' },
                './tailwind.css': './dist/tailwind.css',
                './wasm-binary': './dist/wasm/pkg/rentnerpdf_wasm_bg.wasm',
            },
        }),
    )
    write('README.md', '# Fixture PDF\nLiteral [.*] search\n')
    write(
        'docs/usage.md',
        '# Usage\nCall render(document).\n```tsx\nawait render(<Document />)\n```\n',
    )
    write('dist/index.js', "throw new Error('Engine evaluated')")
    write(
        'dist/index.d.ts',
        "export { render } from './render.js'\nexport type { RenderOptions as Options } from './types.js'\nexport * from './public.js'\n",
    )
    write(
        'dist/render.d.ts',
        "import type { RenderOptions } from './types.js'\nexport declare function render(document: unknown, options?: RenderOptions): Promise<Uint8Array>\n",
    )
    write(
        'dist/types.d.ts',
        "import type { Internal } from './internal.js'\nexport interface RenderOptions { strict?: boolean; value?: Internal }\n",
    )
    write(
        'dist/internal.d.ts',
        "import type { RenderOptions } from './types.js'\nexport interface Internal { nested?: RenderOptions }\n",
    )
    write('dist/public.d.ts', 'export declare const publicHelper: string\n')
    write(
        'dist/react.d.ts',
        'export declare function renderToPdf(element: unknown): Promise<Uint8Array>\n',
    )
    const ai = (await import(
        pathToFileURL(join(root, 'dist/ai.ts')).href
    )) as Ai
    return { root, write, ai }
}

describe('AI entry', () => {
    test('is exported with its types and ships the usage guide', () => {
        expect(packageJson.exports['./ai']).toEqual({
            types: './dist/ai.d.ts',
            import: './dist/ai.js',
        })
        expect(packageJson.files).toContain('README.md')
        expect(packageJson.files).toContain('docs/usage.md')
    })

    test('reads selected manifest fields and fixed packaged documents', async () => {
        const { ai } = await fixture()
        expect(ai.getPackageInfo()).toEqual({
            name: '@rentnerkev/pdf',
            version: '1.2.3',
            description: 'Fixture PDF engine',
            license: 'MIT',
            homepage: 'https://example.invalid',
            repository: { type: 'git', url: 'fixture' },
            exports: expect.any(Object),
            peerDependencies: { react: '^19' },
        })
        expect(ai.getPackageDocumentation().path).toBe('docs/usage.md')
        expect(ai.getPackageDocumentation('readme').content).toContain(
            '# Fixture PDF',
        )
    })

    test('collects public declarations, aliases and star exports with cycle-safe local dependencies', async () => {
        const { ai } = await fixture()
        const api = ai.getPackageApi()
        expect(api.package).toBe('@rentnerkev/pdf')
        expect(api.version).toBe('1.2.3')
        expect(Object.keys(api.subpaths)).toEqual(['.', './react'])
        expect(api.declarations).toHaveLength(6)
        expect(
            api.declarations.every(
                (file) =>
                    file.path.startsWith('dist/') &&
                    file.path.endsWith('.d.ts'),
            ),
        ).toBe(true)
        for (const symbol of ['render', 'Options', 'publicHelper'])
            expect(
                ai.getPackageApi({ subpath: '.', symbol }).declarations.length,
            ).toBeGreaterThan(0)
        expect(
            ai.getPackageApi({ subpath: './react', symbol: 'renderToPdf' })
                .declarations,
        ).toHaveLength(1)
        expect(() =>
            ai.getPackageApi({ subpath: '.', symbol: 'Internal' }),
        ).toThrow('Unknown public symbol')
        expect(() =>
            ai.getPackageApi({ subpath: './react', symbol: 'render' }),
        ).toThrow('Unknown public symbol')
    })

    test('rejects arbitrary document paths, symbols, non-public subpaths and prototype keys', async () => {
        const { ai } = await fixture()
        for (const document of [
            '../package.json',
            'package.json',
            'file:///etc/passwd',
            '__proto__',
        ])
            expect(() =>
                ai.getPackageDocumentation(document as 'usage'),
            ).toThrow('Unknown package document')
        for (const subpath of [
            './ai',
            './tailwind.css',
            './wasm-binary',
            '../package.json',
            '__proto__',
            'constructor',
        ])
            expect(() => ai.getPackageApi({ subpath })).toThrow(
                'Unknown public subpath',
            )
        for (const symbol of ['../private', 'a.b', 'some-name', ''])
            expect(() => ai.getPackageApi({ symbol })).toThrow(
                'Invalid public symbol',
            )
        expect(() =>
            ai.getPackageApi({ symbol: 'MissingPublicSymbol' }),
        ).toThrow('Unknown public symbol')
    })

    test('exposes a type-only namespace alias through its public name', async () => {
        const { ai, write } = await fixture()
        write('dist/index.d.ts', "export type * as ir from './types.js'")
        const api = ai.getPackageApi({ subpath: '.', symbol: 'ir' })
        expect(api.declarations.map(({ path }) => path)).toContain(
            'dist/types.d.ts',
        )
        expect(() =>
            ai.getPackageApi({ subpath: '.', symbol: 'RenderOptions' }),
        ).toThrow('Unknown public symbol')
    })

    test('rejects declaration imports and manifest entries escaping packaged dist', async () => {
        const { ai, write, root } = await fixture()
        write('private.d.ts', 'export declare const privateValue: string')
        write('dist/index.d.ts', "export * from '../private.js'")
        expect(() => ai.getPackageApi({ subpath: '.' })).toThrow(
            'Declaration must remain inside packaged dist',
        )
        const manifest = JSON.parse(
            readFileSync(join(root, 'package.json'), 'utf8'),
        )
        manifest.exports['.'].types = './private.d.ts'
        write('package.json', JSON.stringify(manifest))
        expect(() => ai.getPackageApi({ subpath: '.' })).toThrow(
            'Declaration must remain inside packaged dist',
        )
    })

    test('rejects symlinked declaration directories escaping packaged dist', async () => {
        const { ai, write, root } = await fixture()
        const outside = join(root, 'private')
        mkdirSync(outside)
        write('private/leak.d.ts', 'export declare const leak: string')
        symlinkSync(
            outside,
            join(root, 'dist/linked'),
            process.platform === 'win32' ? 'junction' : 'dir',
        )
        write('dist/index.d.ts', "export * from './linked/leak.js'")
        expect(() => ai.getPackageApi({ subpath: '.' })).toThrow(
            'Declaration must remain inside packaged dist',
        )
    })

    test('searches literally with line numbers and returns exact fenced examples', async () => {
        const { ai } = await fixture()
        expect(ai.searchPackageDocumentation(' [.*] ')).toEqual([
            { path: 'README.md', line: 2, text: 'Literal [.*] search' },
        ])
        expect(ai.searchPackageDocumentation('RENDER(')).toEqual([
            { path: 'docs/usage.md', line: 2, text: 'Call render(document).' },
            {
                path: 'docs/usage.md',
                line: 4,
                text: 'await render(<Document />)',
            },
        ])
        expect(ai.searchPackageDocumentation('   ')).toEqual([])
        expect(ai.searchPackageDocumentation('unmatched.*')).toEqual([])
        expect(ai.getPackageExamples()).toEqual([
            { language: 'tsx', code: 'await render(<Document />)' },
        ])
    })

    test('stays a separate entry that no other module imports', () => {
        const source = fileURLToPath(new URL('../../', import.meta.url))
        const importers = readdirSync(source, { recursive: true })
            .map((file) => String(file).replaceAll('\\', '/'))
            .filter(
                (file) =>
                    /\.tsx?$/.test(file) &&
                    !file.startsWith('tests/') &&
                    file !== 'ai.ts',
            )
            .filter((file) =>
                /from '(?:\.{1,2}\/)+ai(?:\.ts)?'/.test(
                    readFileSync(join(source, file), 'utf8'),
                ),
            )
        expect(importers).toEqual([])
    })
})

describe('AI entry in the compiled package', () => {
    const entry = new URL('../../../../dist/ai.js', import.meta.url)
    const load = async (): Promise<Ai> => {
        if (!existsSync(fileURLToPath(entry)))
            throw new Error(
                'Run bun run build before the tests (dist/ai.js is missing)',
            )
        return (await import(entry.href)) as Ai
    }

    test('reads this package, its guides and every public typed entry', async () => {
        const ai = await load()
        const info = ai.getPackageInfo()
        expect(info.name).toBe(packageJson.name)
        expect(info.version).toBe(packageJson.version)
        expect(info.exports).toEqual(packageJson.exports)
        expect(ai.getPackageDocumentation('readme').path).toBe('README.md')
        expect(ai.getPackageDocumentation().content).toContain('# Usage guide')
        expect(
            ai.searchPackageDocumentation('createEngine').length,
        ).toBeGreaterThan(0)
        expect(ai.getPackageExamples().length).toBeGreaterThan(0)

        const typed = Object.entries(packageJson.exports)
            .filter(
                ([subpath, target]) =>
                    subpath !== './ai' &&
                    typeof target !== 'string' &&
                    'types' in target,
            )
            .map(([subpath]) => subpath)
        const api = ai.getPackageApi()
        expect(Object.keys(api.subpaths)).toEqual(typed)
        for (const file of api.declarations) {
            expect(file.path).toMatch(/^dist\/[\w./-]+\.d\.ts$/)
            expect(file.path.split('/')).not.toContain('..')
        }
        for (const [subpath, symbol] of [
            ['.', 'createEngine'],
            ['.', 'Document'],
            ['.', 'ir'],
            ['./react', 'renderToPdf'],
            ['./react', 'PdfViewer'],
            ['./react', 'PdfViewerProvider'],
            ['./viewer', 'openPdf'],
            ['./viewer', 'PdfViewer'],
            ['./viewer', 'PdfViewerProvider'],
            ['./viewer/core', 'openPdf'],
            ['./worker', 'createWorkerEngine'],
        ] as const)
            expect(
                ai.getPackageApi({ subpath, symbol }).declarations.length,
            ).toBeGreaterThan(0)
    })
})
