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
import { API } from 'typescript/unstable/sync'
import {
    assertDeclarationTargets,
    rewriteDeclaration,
} from '../../../scripts/rewrite-declarations.ts'
import packageJson from '../../../package.json' with { type: 'json' }

const root = fileURLToPath(new URL('../../../', import.meta.url))
const dist = join(root, 'dist')

test('rewrites only TypeScript module specifiers in declarations', () => {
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
    const api = new API({ cwd: root })
    try {
        using snapshot = api.updateSnapshot({ openFiles: [file] })
        const source = snapshot
            .getDefaultProjectForFile(file)
            ?.program.getSourceFile(file)
        if (source === undefined)
            throw new Error('Cannot open test declaration')
        expect(rewriteDeclaration(source)).toBe(expected)
    } finally {
        api.close()
        rmSync(file)
        rmdirSync(dir)
    }
}, 45_000)

test('the emitted declarations have no unresolved relative module paths', () => {
    if (!existsSync(dist)) throw new Error('Run bun run build:ts first')
    const files = [...new Bun.Glob('**/*.d.{ts,mts,cts}').scanSync(dist)].map(
        (file) => join(dist, file),
    )
    expect(files.length).toBeGreaterThan(10)
    const api = new API({ cwd: root })
    try {
        using snapshot = api.updateSnapshot({ openFiles: files })
        for (const file of files) {
            const source = snapshot
                .getDefaultProjectForFile(file)
                ?.program.getSourceFile(file)
            if (source === undefined)
                throw new Error(`Cannot open declaration: ${file}`)
            assertDeclarationTargets(source)
        }
    } finally {
        api.close()
    }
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
                "import { createEngine, document, page, text } from '@rentnerkev/pdf'",
                "import { createWorkerEngine } from '@rentnerkev/pdf/worker'",
                "import { PdfPreview, usePdf } from '@rentnerkev/pdf/react'",
                'const doc = document({}, [page({}, [text("TypeScript 5.7")])])',
                'const engine = await createEngine({ backend: "wasm" })',
                'const typed: Uint8Array = await engine.render(doc)',
                'export { createWorkerEngine, PdfPreview, typed, usePdf }',
            ].join('\n'),
        )
        for (const [module, moduleResolution] of [
            ['NodeNext', 'NodeNext'],
            ['ESNext', 'Bundler'],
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
