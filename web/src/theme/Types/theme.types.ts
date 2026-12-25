import type { RenderWarning } from '../../engine/Types/render-result.types.ts'

/** The warnings of one theme, bounded. */
export interface ThemeWarningList {
    /** Adds an `INVALID_THEME` warning, or counts it once the list is full. */
    readonly add: (message: string, path: string | undefined) => void
    /** The warnings, followed by a summary of the ones that did not fit. */
    readonly list: () => readonly RenderWarning[]
}

/** One app stylesheet of a {@link Theme}. */
export interface ThemeStylesheet {
    /** The CSS text; the engine reads `@theme`, `:root` and scope rules. */
    readonly css: string
    /**
     * Selectors whose custom properties override `:root` ones, for example
     * `.rentner-pdf`: an app keeps dark web tokens on `:root` and paper
     * tokens for PDFs in one stylesheet.
     */
    readonly scopes: readonly string[]
    /** Where the CSS came from, such as a file path; warnings use it as path. */
    readonly source?: string
}

/**
 * App CSS as the source of design tokens (D-22), from `themeFromCss()` or
 * `themeFromCssFile()` (`@rentnerkev/pdf/node`). Pass it to
 * `createEngine({ theme })`. Plain, serializable data.
 */
export interface Theme {
    /** The stylesheets in order; later ones win. */
    readonly stylesheets: readonly ThemeStylesheet[]
    /**
     * `INVALID_THEME` warnings found while collecting the stylesheets, such
     * as an import that was not followed. The engine adds the problems it
     * finds in the CSS itself (`Engine.themeWarnings`).
     */
    readonly warnings: readonly RenderWarning[]
}

/**
 * JS overrides: custom properties applied after every stylesheet, like a
 * final `@theme` block that also beats `:root` and scope tokens.
 * `'initial'` removes a variable, `'--color-*': 'initial'` a namespace.
 */
export type ThemeVariables = Readonly<Record<`--${string}`, string | number>>

/**
 * `EngineOptions.theme`: a theme, JS overrides or a list of both. Every
 * stylesheet applies before every override, in list order.
 */
export type ThemeInput =
    Theme | ThemeVariables | readonly (Theme | ThemeVariables)[]

export interface ThemeFromCssOptions {
    /**
     * Selectors whose custom properties override `:root` ones. Defaults to
     * `['.rentner-pdf']`; `[]` reads `@theme` and `:root` only.
     */
    readonly scopes?: readonly string[]
    /** A name for the CSS in warnings, such as its file path. */
    readonly source?: string
}

export interface ThemeFromCssFileOptions {
    /**
     * Selectors whose custom properties override `:root` ones, in every
     * file. Defaults to `['.rentner-pdf']`.
     */
    readonly scopes?: readonly string[]
    /**
     * The directory relative `@import`s must stay in. Defaults to the
     * directory of the entry file; files of `@rentnerkev/*` packages stay
     * in their package.
     */
    readonly root?: string
}

/** A theme as both backends receive it. */
export interface BackendTheme {
    readonly stylesheets: readonly ThemeStylesheet[]
    readonly variables: readonly (readonly [name: string, value: string])[]
    /** Root font size in CSS pixels; `undefined` keeps 16. */
    readonly rootFontSize: number | undefined
}
