import { expect, test } from 'bun:test'
import {
    existsSync,
    mkdtempSync,
    rmdirSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    assertDeclarationTargets,
    forEachDeclaration,
    rewriteDeclaration,
} from '../rewrite-declarations.ts'
import packageJson from '../../package.json' with { type: 'json' }

const root = fileURLToPath(new URL('../../', import.meta.url))
const dist = join(root, 'dist')

test('rewrites only TypeScript module specifiers in declarations', async () => {
    const dir = mkdtempSync(join(root, '.declaration-test-'))
    const file = join(dir, 'index.d.ts')
    const original = [
        '/** Grüße 😃 — import("./comments.ts") and export {} from "./more.ts" */',
        'import "./side-effect.ts";',
        'import type { Foo } from /* Keep this comment */ "./foo.ts";',
        'import Other = require("./other.cts");',
        'export type { Bar } from "../bar.tsx";',
        'export type Imported = typeof import("./details.mts").details;',
        'export type Nested = `x.${import("./nested.ts").X}`;',
        'declare module "./augmented.ts" { export const flag: boolean; }',
        'export type Path = "./literal.ts";',
        'export declare const path: "from \'./string.ts\'";',
        'export type Template = `from "./template.ts"`;',
        'export { Z } from "@package/module.ts";',
        'export { Y } from "./already.js";',
    ].join('\n')
    const expected = original
        .replace('./side-effect.ts', './side-effect.js')
        .replace('./foo.ts', './foo.js')
        .replace('./other.cts', './other.cjs')
        .replace('../bar.tsx', '../bar.js')
        .replace('./details.mts', './details.mjs')
        .replace('./nested.ts', './nested.js')
        .replace('./augmented.ts', './augmented.js')
    writeFileSync(file, original)
    try {
        await forEachDeclaration(root, [file], (source) => {
            expect(rewriteDeclaration(source)).toBe(expected)
        })
    } finally {
        rmSync(file)
        rmdirSync(dir)
    }
}, 45_000)

test('the emitted declarations have no unresolved relative module paths', async () => {
    if (!existsSync(dist)) throw new Error('Run bun run build:ts first')
    const files = [...new Bun.Glob('**/*.d.{ts,mts,cts}').scanSync(dist)].map(
        (file) => join(dist, file),
    )
    expect(files.length).toBeGreaterThan(10)
    await forEachDeclaration(root, files, assertDeclarationTargets)
}, 45_000)

test('TypeScript 5.7 consumes the emitted declarations in NodeNext and Bundler', async () => {
    const dir = mkdtempSync(join(root, '.declaration-consumer-'))
    const file = join(dir, 'consumer.mts')
    const imports = Object.entries(packageJson.exports)
        .filter(([, target]) => typeof target === 'object' && 'types' in target)
        .map(([subpath]) => {
            const name = `${packageJson.name}${subpath.slice(1)}`
            return `import ${JSON.stringify(name)}`
        })

    try {
        writeFileSync(
            file,
            [
                ...imports,
                "import { createEngine, createWorkerEngine, document, isLineCount, page, rentnerPdfMergeConfig, serveRenderWorker, text, type RentnerPdfClassGroupId, type RentnerPdfMergeConfig, type WorkerEngine, type WorkerEngineOptions } from '@rentnerkev/pdf'",
                "import * as worker from '@rentnerkev/pdf/worker'",
                "import * as tailwindMerge from '@rentnerkev/pdf/tailwind-merge'",
                "import { PdfDownload, PdfPreview, usePdf, viewerGerman, type PdfDownloadProps, type PdfLivePreviewProps, type PdfViewerProps, type PdfViewerProviderProps } from '@rentnerkev/pdf/react'",
                'const doc = document({}, [page({}, [text("TypeScript 5.7")])])',
                'const engine = await createEngine({ backend: "wasm" })',
                'const typed: Uint8Array = await engine.render(doc)',
                // The root and its aliases export the same declarations.
                'const aliases: [typeof worker.createWorkerEngine, typeof worker.serveRenderWorker, typeof tailwindMerge.isLineCount, tailwindMerge.RentnerPdfMergeConfig] = [createWorkerEngine, serveRenderWorker, isLineCount, rentnerPdfMergeConfig]',
                'type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false',
                'const sameTypes: [Same<worker.WorkerEngine, WorkerEngine>, Same<worker.WorkerEngineOptions, WorkerEngineOptions>, Same<tailwindMerge.RentnerPdfClassGroupId, RentnerPdfClassGroupId>, Same<tailwindMerge.RentnerPdfMergeConfig, RentnerPdfMergeConfig>] = [true, true, true, true]',
                // `language={german ? viewerGerman : undefined}`, as in the docs.
                'const language = Math.random() < 0.5 ? viewerGerman : undefined',
                "const languages: [Pick<PdfViewerProps, 'language'>, Pick<PdfViewerProviderProps, 'language'>, Pick<PdfLivePreviewProps<string>, 'language'>] = [{ language }, { language }, { language }]",
                "const download: PdfDownloadProps = { document: doc, fileName: 'invoice.pdf', error: (error) => String(error) }",
                'export { aliases, download, languages, PdfDownload, PdfPreview, sameTypes, typed, usePdf }',
            ].join('\n'),
        )
        for (const [module, moduleResolution, exact] of [
            ['NodeNext', 'NodeNext', 'false'],
            ['ESNext', 'Bundler', 'true'],
        ] as const) {
            const result = Bun.spawnSync(
                [
                    process.execPath,
                    'x',
                    '--package',
                    'typescript@5.7.3',
                    'tsc',
                    '--noEmit',
                    '--strict',
                    '--target',
                    'ES2023',
                    '--lib',
                    'ES2023,DOM,ESNext.Disposable',
                    '--types',
                    'react',
                    '--allowImportingTsExtensions',
                    'false',
                    '--skipLibCheck',
                    'false',
                    '--module',
                    module,
                    '--moduleResolution',
                    moduleResolution,
                    '--exactOptionalPropertyTypes',
                    exact,
                    file,
                ],
                { cwd: root },
            )
            expect(
                result.exitCode,
                result.stdout.toString() + result.stderr.toString(),
            ).toBe(0)
        }
    } finally {
        rmSync(file)
        rmdirSync(dir)
    }
}, 90_000)
