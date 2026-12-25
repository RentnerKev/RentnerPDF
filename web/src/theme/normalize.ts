import type { RenderWarning } from '../engine/Types/render-result.types.ts'
import type {
    BackendTheme,
    Theme,
    ThemeInput,
    ThemeVariables,
} from './Types/theme.types.ts'

function isTheme(input: Theme | ThemeVariables): input is Theme {
    return Array.isArray((input as Partial<Theme>).stylesheets)
}

function variableValue(name: string, value: unknown): string {
    if (typeof value === 'string') return value
    if (typeof value === 'number' && Number.isFinite(value)) {
        return String(value)
    }
    throw new TypeError(
        `theme variable ${name} must be a string or a finite number`,
    )
}

/** `EngineOptions.theme` and `rootFontSize` as the backends receive them. */
interface NormalizedTheme {
    /** `undefined` when the built-in theme applies unchanged. */
    readonly backend: BackendTheme | undefined
    /** Warnings found while collecting the stylesheets (imports). */
    readonly warnings: readonly RenderWarning[]
}

/**
 * Flattens a theme input: all stylesheets in list order, then all JS
 * overrides in list order (later values win).
 */
export function normalizeTheme(
    input: ThemeInput | undefined,
    rootFontSize: number | undefined,
): NormalizedTheme {
    if (rootFontSize !== undefined && typeof rootFontSize !== 'number') {
        throw new TypeError('rootFontSize must be a number of CSS pixels')
    }
    const parts: readonly (Theme | ThemeVariables)[] =
        input === undefined
            ? []
            : Array.isArray(input)
              ? input
              : [input as Theme | ThemeVariables]
    const stylesheets: BackendTheme['stylesheets'][number][] = []
    const variables: [string, string][] = []
    const warnings: RenderWarning[] = []
    for (const part of parts) {
        if (typeof part !== 'object' || part === null) {
            throw new TypeError(
                'theme must be a theme from themeFromCss(), an object of CSS variables or a list of both',
            )
        }
        if (isTheme(part)) {
            // Loops instead of spreading: a spread of a long list throws.
            for (const stylesheet of part.stylesheets)
                stylesheets.push(stylesheet)
            for (const warning of part.warnings ?? []) warnings.push(warning)
        } else {
            for (const [name, value] of Object.entries(part)) {
                variables.push([name, variableValue(name, value)])
            }
        }
    }
    const changed =
        stylesheets.length > 0 ||
        variables.length > 0 ||
        rootFontSize !== undefined
    return {
        backend: changed ? { stylesheets, variables, rootFontSize } : undefined,
        warnings,
    }
}
