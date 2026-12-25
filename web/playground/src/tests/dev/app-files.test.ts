// The development server's preview of an app's own document files: each
// file bundled for the browser with @rentnerkev/pdf left to the page's
// import map, JSX with sources below the app, build errors located in the
// app's files, and a rebuild after changes on disk.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createAppFiles } from '../../../dev/app-files.ts'
import type { AppFiles } from '../../../../../scripts/playground/Types/playground.types.ts'

let app: string

const header = `import { Text } from '@rentnerkev/pdf'

export function Header({ title }: { title: string }) {
    return <Text className="text-xl">{title}</Text>
}
`

beforeAll(async () => {
    app = await mkdtemp(join(tmpdir(), 'rentnerpdf-app-files-'))
    await mkdir(join(app, 'src/components'), { recursive: true })
    await writeFile(join(app, 'package.json'), '{ "name": "app" }')
    await writeFile(join(app, 'src/components/Header.tsx'), header)
    await writeFile(
        join(app, 'src/invoice.tsx'),
        `import { Document, Page } from '@rentnerkev/pdf'
import { Header } from './components/Header'

export default (
    <Document>
        <Page>
            <Header title="Invoice" />
        </Page>
    </Document>
)
`,
    )
    await writeFile(
        join(app, 'src/broken.tsx'),
        "import { missing } from './nowhere'\nexport default missing\n",
    )
})

afterAll(async () => {
    if (app !== undefined) await rm(app, { recursive: true, force: true })
})

describe('createAppFiles', () => {
    test('bundles a document file with its imports and their sources', async () => {
        const files = createAppFiles({
            files: [join(app, 'src/invoice.tsx')],
        })
        try {
            expect(files.list()).toEqual([
                { id: 'src-invoice-tsx', file: 'src/invoice.tsx', version: 1 },
            ])
            const build = await files.build('src-invoice-tsx')
            expect(build).toMatchObject({
                ok: true,
                version: 1,
                module: '/api/app-files/src-invoice-tsx/1/module.js',
                files: ['src/components/Header.tsx', 'src/invoice.tsx'],
            })
            const module = await files.artifact(
                'src-invoice-tsx',
                1,
                'module.js',
            )
            const code = (await module?.text()) ?? ''
            expect(code).toMatch(/from ["']@rentnerkev\/pdf["']/)
            expect(code).toMatch(
                /from ["']@rentnerkev\/pdf\/jsx-dev-runtime["']/,
            )
            expect(code).toContain('"src/components/Header.tsx"')
            expect(code).toContain('lineNumber: 4')
            expect(
                await files.artifact('src-invoice-tsx', 2, 'module.js'),
            ).toBe(undefined)
            expect(
                await files.sourcePath(
                    'src-invoice-tsx',
                    'src/components/Header.tsx',
                ),
            ).toBe(join(app, 'src/components/Header.tsx'))
            expect(
                await files.sourcePath('src-invoice-tsx', 'package.json'),
            ).toBeUndefined()
        } finally {
            files.close()
        }
    })

    test('reports build errors in the app files', async () => {
        const files = createAppFiles({ files: [join(app, 'src/broken.tsx')] })
        try {
            const build = await files.build('src-broken-tsx')
            expect(build).toMatchObject({
                ok: false,
                // The files it read, which the page can show.
                files: ['src/broken.tsx'],
                errors: [
                    {
                        file: 'src/broken.tsx',
                        line: 1,
                        message: expect.stringContaining('./nowhere'),
                    },
                ],
            })
        } finally {
            files.close()
        }
    })

    test('rebuilds after an imported file changes', async () => {
        const changed = Promise.withResolvers<{ id: string; version: number }>()
        let files: AppFiles | undefined
        try {
            files = createAppFiles({
                files: [join(app, 'src/invoice.tsx')],
                delayMs: 20,
                onChange: (id, version) => changed.resolve({ id, version }),
            })
            await files.build('src-invoice-tsx')
            await writeFile(
                join(app, 'src/components/Header.tsx'),
                header
                    .replace('return <Text', 'return (\n        <Text')
                    .replace('</Text>', '</Text>\n    )'),
            )
            const timeout = setTimeout(
                () => changed.reject(new Error('no rebuild after the change')),
                10_000,
            )
            expect(await changed.promise).toEqual({
                id: 'src-invoice-tsx',
                version: 2,
            })
            clearTimeout(timeout)
            const build = await files.build('src-invoice-tsx')
            expect(build).toMatchObject({ ok: true, version: 2 })
            const code =
                (await (
                    await files.artifact('src-invoice-tsx', 2, 'module.js')
                )?.text()) ?? ''
            expect(code).toContain('lineNumber: 5')
        } finally {
            files?.close()
            await writeFile(join(app, 'src/components/Header.tsx'), header)
        }
    })

    test("serves the previous build's module while the next one runs", async () => {
        const id = 'src-invoice-tsx'
        const changed = Promise.withResolvers<void>()
        let files: AppFiles | undefined
        try {
            files = createAppFiles({
                files: [join(app, 'src/invoice.tsx')],
                delayMs: 20,
                onChange: () => changed.resolve(),
            })
            await files.build(id)
            await writeFile(
                join(app, 'src/components/Header.tsx'),
                header.replace('text-xl', 'text-2xl'),
            )
            // The summary counts the rebuild as soon as it starts.
            while (files.list()[0]?.version !== 2) {
                // eslint-disable-next-line no-await-in-loop -- polling waits between checks
                await Bun.sleep(5)
            }
            async function moduleText(version: number) {
                return (
                    (await (
                        await files?.artifact(id, version, 'module.js')
                    )?.text()) ?? ''
                )
            }
            expect(await moduleText(1)).toContain('text-xl')
            await changed.promise
            expect(await moduleText(1)).toContain('text-xl')
            expect(await moduleText(2)).toContain('text-2xl')
        } finally {
            files?.close()
            await writeFile(join(app, 'src/components/Header.tsx'), header)
        }
    })

    test('rejects files that do not exist', () => {
        expect(() =>
            createAppFiles({ files: [join(app, 'src/none.tsx')] }),
        ).toThrow('does not exist')
    })
})
