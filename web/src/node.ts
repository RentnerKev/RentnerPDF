// `@rentnerkev/pdf/node`: helpers that read files with `node:fs`. Browser
// and edge bundles import `@rentnerkev/pdf` only and never touch the file
// system. The theme reader's limits are documented in 07 – Security and
// not exported: they are tuning constants, not API.
export { themeFromCssFile } from './theme/theme-from-css-file.ts'
export type { ThemeFromCssFileOptions } from './theme/Types/theme.types.ts'
