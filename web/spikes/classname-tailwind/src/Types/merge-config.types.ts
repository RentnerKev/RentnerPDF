/**
 * Structural subset of tailwind-merge v3's config types, so the config object
 * ships without a dependency on tailwind-merge.
 */
export type ClassValidator = (classPart: string) => boolean

export type ClassDefinition =
    | string
    | ClassValidator
    | { readonly [part: string]: readonly ClassDefinition[] }

export type RentnerPdfClassGroupId =
    'rentnerpdf-widows' | 'rentnerpdf-orphans' | 'rentnerpdf-repeat-header'

export interface RentnerPdfMergeConfig {
    readonly extend: {
        readonly classGroups: {
            readonly [
                group in RentnerPdfClassGroupId | 'break-after'
            ]: readonly ClassDefinition[]
        }
    }
}

export interface MergeCase {
    readonly name: string
    readonly input: string
    /**
     * Set when plain `twMerge` changes the result because the class needs a
     * theme-aware tailwind-merge config (custom `--text-*` sizes).
     */
    readonly needsThemeConfig?: boolean
}

export interface MergeFixtureCase extends MergeCase {
    readonly merged: string
    readonly mergedWithConfig: string
}

export interface MergeFixture {
    readonly generatedWith: {
        readonly tailwindMerge: string
        readonly clsx: string
    }
    readonly cases: readonly MergeFixtureCase[]
}
