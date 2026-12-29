// `configurePdf()`: the options of the engines that the package creates on
// its own, for `render()` and the others without `engine`, and for the worker
// of the components in the browser.
import type { EngineOptions } from './Types/engine.types.ts'
import type { PdfConfig } from './Types/pdf-config.types.ts'
import type { RenderWarning } from './Types/render-result.types.ts'
import { warningReporter } from './warning-reporter.ts'

let current: PdfConfig | undefined

/**
 * Sets fonts, the theme and other options once for all renders that get no
 * `engine`: `render()`, `renderToPdf()`, `pdfResponse()` and the others, and
 * `usePdf()`, `<PdfPreview>` and `<PdfDownload>` in the browser.
 *
 * ```ts
 * // pdf.config.ts
 * configurePdf(async () => ({
 *     fonts: [await readFile('fonts/Brand.woff2')],
 * }))
 * ```
 *
 * Call it outside of functions and components, in a file that is imported
 * where you render. The engine starts with the first render. Another call
 * replaces all options, for the renders that start afterwards.
 */
export function configurePdf(config: PdfConfig): void {
    if (
        typeof config !== 'function' &&
        (typeof config !== 'object' || config === null || 'then' in config)
    )
        throw new TypeError(
            'configurePdf() takes the options of createEngine(), or a function that returns them, such as async () => ({ fonts: [await readFile(…)] })',
        )
    current = config
}

/** The configuration, a new value after every call of `configurePdf()`. */
export function pdfConfig(): PdfConfig | undefined {
    return current
}

/**
 * Creates an engine with the options of `config`: at once, or as soon as its
 * function has returned them.
 */
export function openConfigured<
    Engine extends { readonly themeWarnings: readonly RenderWarning[] },
>(
    config: PdfConfig | undefined,
    create: (options: EngineOptions | undefined) => Promise<Engine>,
): Promise<Engine> {
    async function open(options: EngineOptions | undefined): Promise<Engine> {
        const engine = await create(options)
        // Nobody can ask this engine for them.
        warningReporter(options?.onWarning)(undefined)?.(engine.themeWarnings)
        return engine
    }
    return typeof config === 'function'
        ? Promise.resolve().then(config).then(open)
        : open(config)
}
