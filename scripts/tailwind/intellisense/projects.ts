// Throwaway projects for the IntelliSense check, all inside a temporary
// directory that the caller deletes: a stand-in for the published package,
// the language server, a Bun-only service and a copy of TanstackDummy.
import { cp, mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { $ } from 'bun'
import { tailwindCssPath } from '../design-system.ts'
import type { ScenarioProject } from './Types/intellisense.ts'

/** The language server inside the Tailwind CSS IntelliSense extension. */
export const LANGUAGE_SERVER_VERSION = '0.16.0'
/** The Tailwind version the engine embeds. */
const TAILWIND_VERSION = '4.3.5'

const writeJson = (path: string, value: unknown) =>
    writeFile(path, `${JSON.stringify(value, null, 4)}\n`)

/** A stand-in for the published package: only `./tailwind.css` is needed. */
export async function createPdfPackage(tempRoot: string): Promise<void> {
    const packageRoot = join(tempRoot, 'pdf-package')
    await mkdir(join(packageRoot, 'dist'), { recursive: true })
    await cp(tailwindCssPath, join(packageRoot, 'dist/tailwind.css'))
    await writeJson(join(packageRoot, 'package.json'), {
        name: '@rentnerkev/pdf',
        version: '0.0.0-intellisense',
        private: true,
        exports: {
            './tailwind.css': './dist/tailwind.css',
            './package.json': './package.json',
        },
    })
}

/** Installs the language server; returns its entry script. */
export async function installLanguageServer(tempRoot: string): Promise<string> {
    const root = join(tempRoot, 'language-server')
    await mkdir(root, { recursive: true })
    await writeJson(join(root, 'package.json'), {
        name: 'language-server',
        private: true,
        devDependencies: {
            '@tailwindcss/language-server': LANGUAGE_SERVER_VERSION,
        },
    })
    await $`bun install --ignore-scripts`.cwd(root).quiet()
    return join(
        root,
        'node_modules/@tailwindcss/language-server/bin/tailwindcss-language-server',
    )
}

const probeExpectations = {
    completions: [
        {
            marker: '$CLASSNAME$',
            labels: [
                'keep-with-next',
                'repeat-header',
                'widows-2',
                'orphans-3',
                'break-inside-avoid',
                'bg-paper',
                'text-ink',
                'p-page',
                'w-full',
            ],
        },
        {
            marker: '$CN$',
            labels: ['widows-2', 'keep-with-next', 'text-red-600'],
        },
        {
            marker: '$ROW$',
            labels: ['bg-gray-50', 'break-inside-avoid'],
        },
    ],
    hovers: [
        { className: 'keep-with-next', contains: 'break-after: avoid' },
        { className: 'widows-2', contains: 'widows: 2' },
    ],
} as const

const probe = (importLine: string): string => `${importLine}
import { cn } from './cn'

export function IntellisenseProbe({ overdue }: { overdue: boolean }) {
    return (
        <Document>
            <Page className="p-page">
                <View className="flex gap-4 keep-with-next $CLASSNAME$" />
                <Text className={cn('text-sm widows-2', overdue && 'font-bold $CN$')}>
                    Total
                </Text>
                <Table data={[]} columns={[]} rowClassName="border-b $ROW$" />
            </Page>
        </Document>
    )
}
`

/** (a) A Bun-only service: `tailwindcss` as dev dependency and an editor-only CSS entry. */
export async function createBunServiceProject(
    tempRoot: string,
): Promise<ScenarioProject> {
    const root = join(tempRoot, 'bun-service')
    await mkdir(join(root, 'src'), { recursive: true })
    await writeJson(join(root, 'package.json'), {
        name: 'pdf-service-example',
        private: true,
        type: 'module',
        dependencies: { '@rentnerkev/pdf': 'file:../pdf-package' },
        devDependencies: { tailwindcss: TAILWIND_VERSION },
    })
    await writeFile(
        join(root, 'pdf.css'),
        [
            '/* Editor-only CSS entry: Tailwind CSS IntelliSense reads it; nothing builds it. */',
            "@import 'tailwindcss';",
            "@import '@rentnerkev/pdf/tailwind.css';",
            '',
            '@theme {',
            '    --color-brand: #0f766e;',
            '}',
            '',
        ].join('\n'),
    )
    await $`bun install --ignore-scripts`.cwd(root).quiet()
    return {
        name: 'Bun-only service',
        root,
        probePath: 'src/intellisense-probe.tsx',
        probeTemplate: probe(
            `/** @jsxImportSource @rentnerkev/pdf */\nimport { Document, Page, Table, Text, View } from '@rentnerkev/pdf'`,
        ),
        ...probeExpectations,
    }
}

/** (b) A copy of the TanstackDummy reference app with one added `@import`. */
export async function createTanstackDummyProject(
    tempRoot: string,
    source: string,
): Promise<ScenarioProject> {
    const root = join(tempRoot, 'tanstack-dummy')
    // Committed files only: a shallow clone never touches the original
    // working tree or its node_modules.
    await $`git clone --quiet --depth 1 --no-local ${pathToFileURL(source).href} ${root}`.quiet()
    await $`bun add --ignore-scripts @rentnerkev/pdf@file:../pdf-package`
        .cwd(root)
        .quiet()
    const stylesPath = join(root, 'web/src/styles.css')
    const styles = await Bun.file(stylesPath).text()
    const anchor = "@import 'tailwindcss';\n"
    const at = styles.indexOf(anchor)
    if (at < 0) throw new Error('web/src/styles.css has no tailwindcss import')
    await Bun.write(
        stylesPath,
        `${styles.slice(0, at + anchor.length)}@import '@rentnerkev/pdf/tailwind.css';\n${styles.slice(at + anchor.length)}`,
    )
    return {
        name: 'TanstackDummy copy',
        root,
        probePath: 'web/src/features/Pdf/IntellisenseProbe.tsx',
        probeTemplate: probe(
            `import { Document, Page, Table, Text, View } from '@rentnerkev/pdf/react'`,
        ),
        ...probeExpectations,
    }
}
