// `@rentnerkev/pdf/node`: helpers that read files with `node:fs`. Browser
// and edge bundles import `@rentnerkev/pdf` only and never touch the file
// system.
export {
    MAX_IMPORT_DEPTH,
    MAX_IMPORTS_PER_FILE,
    MAX_THEME_BYTES,
    MAX_THEME_FILE_BYTES,
    MAX_THEME_FILES,
    themeFromCssFile,
} from './theme/theme-from-css-file.ts'
export type { ThemeFromCssFileOptions } from './theme/Types/theme.ts'
