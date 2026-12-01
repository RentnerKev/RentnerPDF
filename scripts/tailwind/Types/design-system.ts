/** A variant as Tailwind's design system lists it. */
export interface DesignSystemVariant {
    readonly name: string
    readonly isArbitrary: boolean
    readonly hasDash: boolean
    readonly values: readonly string[]
}

/**
 * The part of Tailwind's internal design system the tooling uses. Typed
 * here because TypeScript 7.0.2 does not finish checking code that infers
 * Tailwind's full `DesignSystem` type.
 */
export interface DesignSystem {
    getClassList(): readonly (readonly [name: string, ...rest: unknown[]])[]
    getVariants(): readonly DesignSystemVariant[]
    candidatesToCss(classes: readonly string[]): readonly (string | null)[]
    resolveThemeValue(path: string): string | undefined
}

/** A stylesheet loaded for `@import`. */
export interface LoadedStylesheet {
    readonly path: string
    readonly base: string
    readonly content: string
}

export type LoadDesignSystem = (
    css: string,
    options: {
        readonly base: string
        readonly loadStylesheet: (
            id: string,
            base: string,
        ) => Promise<LoadedStylesheet>
    },
) => Promise<DesignSystem>
