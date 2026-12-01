// The corpus theme (fixtures/themes/corpus.json): the stylesheets and JS
// overrides every corpus engine reads, in TypeScript and in the Rust suites.
import { readFileSync } from 'node:fs'
import { type ThemeInput, themeFromCss } from '../../index.ts'
import type { CorpusThemeFile } from './Types/corpus.ts'

const fixtures = new URL('../../../../fixtures/', import.meta.url)

const file = JSON.parse(
    readFileSync(new URL('themes/corpus.json', fixtures), 'utf8'),
) as CorpusThemeFile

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
