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

/** An `@rentnerkev/<package>/<path>` import, split. */
export interface PackageImport {
    /** The package name, such as `@rentnerkev/table`. */
    readonly name: string
    /** The file inside the package, such as `theme.css`. */
    readonly path: string
}

/** An import resolved to a real file and the root its own imports stay in. */
export interface ResolvedImport {
    readonly file: string
    readonly root: string
}

/** How `themeFromCssFile()` treats an import. */
export type ImportKind =
    /** `./x.css` or `../x.css`, below the importer's root. */
    | 'relative'
    /**
     * `x.css` without `./`: read like `./x.css` when that file exists,
     * otherwise a package (never read, no warning).
     */
    | 'bare'
    /** `@rentnerkev/<package>/<file>.css`, resolved from the importer. */
    | 'package'
    /** Built into the engine: `tailwindcss` and `@rentnerkev/pdf/tailwind.css`. */
    | 'built-in'
    /** Remote URLs and other packages: never read, no warning. */
    | 'skipped'
    /** Absolute paths and `file:` URLs: never read, with a warning. */
    | 'refused'
