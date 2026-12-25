// `@rentnerkev/pdf/tailwind-merge`: an alias of the tailwind-merge exports
// of the package root, kept in 1.x. The config object for tailwind-merge's
// `extendTailwindMerge`, without a dependency on tailwind-merge.
export { isLineCount, rentnerPdfMergeConfig } from './tailwind/merge-config.ts'
export type {
    ClassDefinition,
    ClassValidator,
    RentnerPdfClassGroupId,
    RentnerPdfMergeConfig,
} from './tailwind/Types/merge-config.types.ts'
