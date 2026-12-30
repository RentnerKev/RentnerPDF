// The steps every engine takes before a backend renders: `createEngine`
// options are validated and converted once, and each render input becomes
// an IR document (elements are evaluated, IR documents pass through). The
// Web Worker engine (`createWorkerEngine()`) shares them with
// `createEngine`.
import type { DocumentInput } from '../ir/Types/input.types.ts'
import { isElement } from '../jsx/element.ts'
import { componentName, describe, invalid } from '../jsx/evaluate-errors.ts'
import { evaluate, evaluateSync } from '../jsx/evaluate.ts'
import type { Scope } from '../jsx/Types/context.types.ts'
import type { Evaluated } from '../jsx/Types/evaluate.types.ts'
import { normalizeTheme } from '../theme/normalize.ts'
import { resolveAssetBaseUrl } from './asset-base.ts'
import { fontFiles } from './font-files.ts'
import { engineNumbers } from './options.ts'
import { toWarning } from './render-result.ts'
import type {
    BackendWarning,
    PreparedEngineOptions,
} from './Types/backend.types.ts'
import type { EngineOptions, RenderInput } from './Types/engine.types.ts'
import type { RenderWarning } from './Types/render-result.types.ts'

/**
 * Validates `options` (fonts, threads, cache sizes, limits, theme, asset
 * base URL) and converts them into the backends' settings; throws before
 * any engine exists.
 */
export function prepareEngineOptions(
    options: EngineOptions,
): PreparedEngineOptions {
    const fonts = fontFiles(options.fonts)
    const numbers = engineNumbers(options)
    const theme = normalizeTheme(options.theme, options.rootFontSize)
    return {
        fonts,
        settings: {
            fontFallback: options.fontFallback?.map((rule) => ({
                ...rule,
                families: [...rule.families],
            })),
            strict: options.strict ?? false,
            imageCacheBytes: numbers.imageCacheBytes,
            shapedRunsMax: numbers.shapedRunsMax,
            threads: numbers.threads,
            limits: numbers.limits,
            theme: theme.backend,
        },
        defaultFont: options.defaultFont !== false,
        assetBaseUrl: resolveAssetBaseUrl(options.assetBaseUrl),
        themeWarnings: theme.warnings,
    }
}

/** `Engine.themeWarnings`: the collected warnings, then the backend's. */
export function engineThemeWarnings(
    collected: readonly RenderWarning[],
    backend: readonly BackendWarning[],
): readonly RenderWarning[] {
    return Object.freeze([
        ...collected,
        ...backend.map((warning) => toWarning(warning, undefined)),
    ])
}

/**
 * Passes an IR document through and rejects everything else, such as the
 * element of another JSX runtime or a component that is no element yet.
 */
function documentOf(input: DocumentInput): Evaluated {
    // Without type checks, anything can arrive here.
    const value: unknown = input
    if (
        typeof value === 'object' &&
        value !== null &&
        'pages' in value &&
        Array.isArray(value.pages)
    ) {
        return { document: input }
    }
    const example =
        typeof value === 'function' ? componentName(value) : 'Report'
    throw invalid(
        `Expected an element such as <${example} /> or a document with a list of pages, found ${describe(value)}`,
        undefined,
    )
}

/**
 * Evaluates an element to the IR, until `signal` aborts; IR documents pass
 * through. The element is in `scope` from its start (see `evaluate`).
 */
export async function prepareInput(
    input: RenderInput,
    signal?: AbortSignal,
    scope?: Scope,
): Promise<Evaluated> {
    return isElement(input) ? evaluate(input, signal, scope) : documentOf(input)
}

/** Like {@link prepareInput}, for synchronous component trees. */
export function prepareInputSync(input: RenderInput): Evaluated {
    return isElement(input) ? evaluateSync(input) : documentOf(input)
}
