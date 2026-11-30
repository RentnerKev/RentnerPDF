import { clsx } from 'clsx'
import { extendTailwindMerge, twMerge } from 'tailwind-merge'

import packageJson from '../package.json' with { type: 'json' }
import { mergeCases } from './merge-cases.ts'
import { rentnerPdfMergeConfig } from './tailwind-merge.ts'
import type {
    MergeFixture,
    RentnerPdfClassGroupId,
} from './Types/merge-config.types.ts'

/**
 * An app's own merge config: RentnerPDF's class groups plus its custom
 * `--text-title` size, which tailwind-merge cannot know without the theme.
 */
export const appTwMerge = extendTailwindMerge<RentnerPdfClassGroupId>({
    extend: {
        classGroups: rentnerPdfMergeConfig.extend.classGroups,
        theme: { text: ['title'] },
    },
})

export function buildMergeFixture(): MergeFixture {
    return {
        generatedWith: {
            tailwindMerge: packageJson.devDependencies['tailwind-merge'],
            clsx: packageJson.devDependencies.clsx,
        },
        cases: mergeCases.map(({ name, input, needsThemeConfig }) => ({
            name,
            input,
            needsThemeConfig,
            merged: twMerge(clsx(input)),
            mergedWithConfig: appTwMerge(clsx(input)),
        })),
    }
}

export const mergeFixturePath = new URL(
    '../fixtures/merge-cases.json',
    import.meta.url,
)

export function serializeMergeFixture(fixture: MergeFixture): string {
    return `${JSON.stringify(fixture, null, 4)}\n`
}
