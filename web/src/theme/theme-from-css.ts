import type { RenderWarning } from '../engine/Types/render-result.ts'
import { cssImports, importKind } from './css-imports.ts'
import type {
    Theme,
    ThemeFromCssOptions,
    ThemeStylesheet,
} from './Types/theme.ts'

/**
 * The scope selectors `themeFromCss()` and `themeFromCssFile()` read when
 * none are given: custom properties on `.rentner-pdf` override `:root` ones.
 */
export const DEFAULT_THEME_SCOPES: readonly string[] = Object.freeze([
    '.rentner-pdf',
])

/** Validates `scopes` (a list of selectors) and copies it. */
export const themeScopes = (
    scopes: readonly string[] | undefined,
): readonly string[] => {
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
export const themeStylesheet = (
    css: string,
    scopes: readonly string[],
    source: string | undefined,
): ThemeStylesheet =>
    Object.freeze({
        css,
        scopes,
        ...(source === undefined ? {} : { source }),
    })

/** An `INVALID_THEME` warning, optionally at a stylesheet. */
export const themeWarning = (
    message: string,
    path: string | undefined,
): RenderWarning =>
    Object.freeze({
        code: 'INVALID_THEME' as const,
        message,
        ...(path === undefined ? {} : { path }),
    })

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
    const warnings = cssImports(css)
        .filter((cssImport) => {
            const kind = importKind(cssImport)
            return kind === 'relative' || kind === 'package'
        })
        .map(({ specifier }) =>
            themeWarning(
                `\`@import '${specifier}'\` is not followed by themeFromCss(); use themeFromCssFile() from @rentnerkev/pdf/node or pass that file's CSS as well`,
                path,
            ),
        )
    return Object.freeze({
        stylesheets: Object.freeze([
            themeStylesheet(css, scopes, options.source),
        ]),
        warnings: Object.freeze(warnings),
    })
}
