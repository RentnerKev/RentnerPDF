import { cssImports, importKind } from './css-imports.ts'
import type {
    Theme,
    ThemeFromCssOptions,
    ThemeStylesheet,
} from './Types/theme.types.ts'
import { themeWarningList } from './warnings.ts'

/**
 * The scope selectors `themeFromCss()` and `themeFromCssFile()` read when
 * none are given: custom properties on `.rentner-pdf` override `:root` ones.
 */
export const DEFAULT_THEME_SCOPES: readonly string[] = Object.freeze([
    '.rentner-pdf',
])

/** Validates `scopes` (a list of selectors) and copies it. */
export function themeScopes(
    scopes: readonly string[] | undefined,
): readonly string[] {
    if (scopes === undefined) return DEFAULT_THEME_SCOPES
    if (
        !Array.isArray(scopes) ||
        !scopes.every((scope) => typeof scope === 'string')
    ) {
        throw new TypeError('scopes must be an array of selector strings')
    }
    return Object.freeze([...scopes])
}

/** A frozen stylesheet entry. */
export function themeStylesheet(
    css: string,
    scopes: readonly string[],
    source: string | undefined,
): ThemeStylesheet {
    return Object.freeze({
        css,
        scopes,
        ...(source === undefined ? {} : { source }),
    })
}

/**
 * Reads design tokens from app CSS, such as a Tailwind CSS entry with
 * `@theme` blocks (D-22). The engine reads `@theme` variables, custom
 * properties on `:root` and on the scope selectors (default
 * `.rentner-pdf`) and `@media print` blocks; it never runs Tailwind or
 * fetches anything. `@import`s are not followed: use `themeFromCssFile()`
 * from `@rentnerkev/pdf/node` for files that import others.
 *
 * ```ts
 * const engine = await createEngine({
 *     theme: themeFromCss(`@theme { --color-brand: #0f766e; }`),
 * })
 * ```
 *
 * Problems in the CSS never throw: `engine.themeWarnings` lists them.
 */
export function themeFromCss(
    css: string,
    options: ThemeFromCssOptions = {},
): Theme {
    if (typeof css !== 'string') {
        throw new TypeError('themeFromCss() expects the CSS text as a string')
    }
    const scopes = themeScopes(options.scopes)
    const path = options.source
    const warnings = themeWarningList()
    for (const cssImport of cssImports(css)) {
        const kind = importKind(cssImport)
        if (kind !== 'relative' && kind !== 'bare' && kind !== 'package')
            continue
        warnings.add(
            `\`@import '${cssImport.specifier}'\` is not followed by themeFromCss(); use themeFromCssFile() from @rentnerkev/pdf/node or pass that file's CSS as well`,
            path,
        )
    }
    return Object.freeze({
        stylesheets: Object.freeze([
            themeStylesheet(css, scopes, options.source),
        ]),
        warnings: warnings.list(),
    })
}
