// tailwind-merge's output for the merge cases, committed as
// fixtures/classname/tailwind-merge.json for the Rust merge test.
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { clsx } from 'clsx'
import { extendTailwindMerge, twMerge } from 'tailwind-merge'
import packageJson from '../../package.json' with { type: 'json' }
import {
    type RentnerPdfClassGroupId,
    rentnerPdfMergeConfig,
} from '../../web/src/tailwind-merge.ts'
import { mergeCases } from './merge-cases.ts'
import type { MergeFixture } from './Types/merge-fixture.types.ts'

/**
 * An app's own merge config: RentnerPDF's class groups plus its custom
 * `--text-title` size, which tailwind-merge cannot know without the theme.
 */
export const appTwMerge = extendTailwindMerge<RentnerPdfClassGroupId>({
    extend: {
        classGroups: rentnerPdfMergeConfig.extend.classGroups,
        theme: { text: ['title'] },
    },
    override: rentnerPdfMergeConfig.override,
})

export function buildMergeFixture(): MergeFixture {
    return {
        generatedWith: {
            tailwindMerge: packageJson.devDependencies['tailwind-merge'],
            clsx: packageJson.devDependencies.clsx,
        },
        cases: mergeCases.map(({ name, input, needsThemeConfig }) =>
            needsThemeConfig === undefined
                ? {
                      name,
                      input,
                      merged: twMerge(clsx(input)),
                      mergedWithConfig: appTwMerge(clsx(input)),
                  }
                : {
                      name,
                      input,
                      needsThemeConfig,
                      merged: twMerge(clsx(input)),
                      mergedWithConfig: appTwMerge(clsx(input)),
                  },
        ),
    }
}

export const mergeFixturePath = resolve(
    fileURLToPath(new URL('../../', import.meta.url)),
    'fixtures/classname/tailwind-merge.json',
)

export function serializeMergeFixture(fixture: MergeFixture): string {
    return `${JSON.stringify(fixture, null, 4)}\n`
}
