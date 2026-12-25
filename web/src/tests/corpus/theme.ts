// The corpus theme (fixtures/themes/corpus.json): the stylesheets and JS
// overrides every corpus engine reads, in TypeScript and in the Rust suites,
// and the corpus fonts (fixtures/fonts/corpus.json) they register.
import { readFileSync } from 'node:fs'
import { type ThemeInput, themeFromCss } from '../../index.ts'
import type { CorpusFontsFile, CorpusThemeFile } from './Types/corpus.types.ts'

const fixtures = new URL('../../../../fixtures/', import.meta.url)

const file = JSON.parse(
    readFileSync(new URL('themes/corpus.json', fixtures), 'utf8'),
) as CorpusThemeFile

const root = new URL('../../../../', import.meta.url)

const fonts = JSON.parse(
    readFileSync(new URL('fonts/corpus.json', fixtures), 'utf8'),
) as CorpusFontsFile

/**
 * `EngineOptions.fonts` for the corpus documents (`fixtures/fonts/corpus.json`):
 * Noto Sans first, so it stays the default family, then the fonts of the S6
 * typography documents (scripts, color emoji, a variable font).
 */
export const corpusFonts: readonly Uint8Array[] = fonts.fonts.map(
    (path) => new Uint8Array(readFileSync(new URL(path, root))),
)

/** `EngineOptions.theme` for the corpus documents. */
export const corpusTheme: ThemeInput = [
    ...file.stylesheets.map(({ path, scopes }) =>
        themeFromCss(readFileSync(new URL(path, fixtures), 'utf8'), {
            source: path,
            ...(scopes === undefined ? {} : { scopes }),
        }),
    ),
    file.variables,
]
