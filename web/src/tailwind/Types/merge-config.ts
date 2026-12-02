/**
 * The structural subset of tailwind-merge v3's config types that
 * `rentnerPdfMergeConfig` uses, so the package ships the config without a
 * dependency on tailwind-merge. `extendTailwindMerge` accepts it as is.
 */
export type ClassValidator = (classPart: string) => boolean

export type ClassDefinition =
    | string
    | ClassValidator
    | { readonly [part: string]: readonly ClassDefinition[] }

/**
 * The class groups RentnerPDF adds; pass it to `extendTailwindMerge` as the
 * additional class group id type.
 */
export type RentnerPdfClassGroupId =
    'rentnerpdf-widows' | 'rentnerpdf-orphans' | 'rentnerpdf-repeat-header'

/** The config object for `extendTailwindMerge`. */
export interface RentnerPdfMergeConfig {
    readonly extend: {
        readonly classGroups: {
            readonly [
                group in RentnerPdfClassGroupId | 'break-after'
            ]: readonly ClassDefinition[]
        }
    }
    readonly override: {
        readonly conflictingClassGroups: {
            readonly 'font-size': readonly string[]
        }
    }
}
