/** A class list of the tailwind-merge equivalence check. */
export interface MergeCase {
    readonly name: string
    readonly input: string
    /**
     * Set when plain `twMerge` changes the result and only the configured
     * one keeps it: custom `--text-*` sizes need the theme, and a font size
     * after `leading-*` needs `rentnerPdfMergeConfig`'s Tailwind CSS v4
     * font-size override.
     */
    readonly needsThemeConfig?: boolean
}

/** A case with tailwind-merge's output. */
export interface MergeFixtureCase extends MergeCase {
    /** Output of plain `twMerge`. */
    readonly merged: string
    /** Output of `twMerge` extended with RentnerPDF's config and the app theme. */
    readonly mergedWithConfig: string
}

/** `fixtures/classname/tailwind-merge.json`. */
export interface MergeFixture {
    readonly generatedWith: {
        readonly tailwindMerge: string
        readonly clsx: string
    }
    readonly cases: readonly MergeFixtureCase[]
}
