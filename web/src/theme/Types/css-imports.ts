/** A top-level `@import` statement of a stylesheet. */
export interface CssImport {
    /** The URL or specifier, such as `./theme.css` or `@rentnerkev/table/theme.css`. */
    readonly specifier: string
    /** Whether it was written as `url(…)`. */
    readonly url: boolean
    /**
     * The media query list after the specifier, without `layer(…)`,
     * `supports(…)` and Tailwind's `source(…)`, `theme(…)` and `prefix(…)`;
     * empty when absent.
     */
    readonly media: string
}

/** How `themeFromCssFile()` treats an import. */
export type ImportKind =
    /** `./x.css` or `../x.css`, below the importer's root. */
    | 'relative'
    /** `@rentnerkev/<package>/<file>.css`, resolved from the importer. */
    | 'package'
    /** Built into the engine: `tailwindcss` and `@rentnerkev/pdf/tailwind.css`. */
    | 'built-in'
    /** Remote URLs and other packages: never read, no warning. */
    | 'skipped'
    /** Absolute paths and `file:` URLs: never read, with a warning. */
    | 'refused'
