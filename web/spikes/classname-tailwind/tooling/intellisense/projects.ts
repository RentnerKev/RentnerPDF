/**
 * Builds throwaway projects for the IntelliSense check. Everything lives in a
 * temporary directory that the caller deletes.
 */
import { cp, mkdir, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { $ } from 'bun'

import type { ScenarioProject } from './Types/intellisense.types.ts'

const spikeRoot = resolve(import.meta.dir, '../..')

/** A stand-in for the published package: only `./tailwind.css` is needed. */
async function createPdfPackage(tempRoot: string): Promise<void> {
    const packageRoot = join(tempRoot, 'pdf-package')
    await mkdir(packageRoot, { recursive: true })
    await cp(join(spikeRoot, 'tailwind.css'), join(packageRoot, 'tailwind.css'))
    const manifest = {
        name: '@rentnerkev/pdf',
        version: '0.0.0-spike',
        private: true,
        exports: {
            './tailwind.css': './tailwind.css',
            './package.json': './package.json',
        },
    }
    await writeFile(
        join(packageRoot, 'package.json'),
        `${JSON.stringify(manifest, null, 4)}\n`,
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
    ],
    hovers: [
        { className: 'keep-with-next', contains: 'break-after: avoid' },
        { className: 'widows-2', contains: 'widows: 2' },
    ],
} as const

function probe(importLine: string): string {
    return `${importLine}
import { cn } from './cn'

export function IntellisenseProbe({ overdue }: { overdue: boolean }) {
    return (
        <Document>
            <Page className="p-page">
                <View className="flex gap-4 keep-with-next $CLASSNAME$" />
                <Text className={cn('text-sm widows-2', overdue && 'font-bold $CN$')}>
                    Total
                </Text>
            </Page>
        </Document>
    )
}
`
}

/** (a) Bun-only service: tailwindcss as dev dependency and an editor-only CSS entry. */
export async function createBunServiceProject(
    tempRoot: string,
): Promise<ScenarioProject> {
    await createPdfPackage(tempRoot)
    const root = join(tempRoot, 'bun-service')
    await cp(join(spikeRoot, 'fixtures/bun-service'), root, { recursive: true })
    await $`bun install --ignore-scripts`.cwd(root).quiet()
    return {
        name: 'Bun-only service',
        root,
        probePath: 'src/intellisense-probe.tsx',
        probeTemplate: probe(
            `/** @jsxImportSource @rentnerkev/pdf */\nimport { Document, Page, Text, View } from '@rentnerkev/pdf'`,
        ),
        ...probeExpectations,
    }
}

/** (b) Copy of the TanstackDummy reference app with one added @import. */
export async function createTanstackDummyProject(
    tempRoot: string,
    source: string,
): Promise<ScenarioProject> {
    await createPdfPackage(tempRoot)
    const root = join(tempRoot, 'tanstack-dummy')
    // Committed files only: a shallow clone never touches the original
    // working tree or its node_modules.
    const sourceUrl = pathToFileURL(source).href
    await $`git clone --quiet --depth 1 --no-local ${sourceUrl} ${root}`.quiet()
    await $`bun add --ignore-scripts @rentnerkev/pdf@file:../pdf-package`
        .cwd(root)
        .quiet()
    const stylesPath = join(root, 'web/src/styles.css')
    const styles = await Bun.file(stylesPath).text()
    await Bun.write(
        stylesPath,
        styles.replace(
            "@import 'tailwindcss';\n",
            "@import 'tailwindcss';\n@import '@rentnerkev/pdf/tailwind.css';\n",
        ),
    )
    return {
        name: 'TanstackDummy copy',
        root,
        probePath: 'web/src/features/Pdf/IntellisenseProbe.tsx',
        probeTemplate: probe(
            `import { Document, Page, Text, View } from '@rentnerkev/pdf/react'`,
        ),
        ...probeExpectations,
    }
}
