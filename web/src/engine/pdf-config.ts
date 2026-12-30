// `configurePdf()`: the options of the engines that the package creates on
// its own, for `render()` and the others without `engine`, and for the worker
// of the components in the browser.
import type { EngineOptions } from './Types/engine.types.ts'
import type { CurrentConfig, PdfConfig } from './Types/pdf-config.types.ts'
import type { RenderWarning } from './Types/render-result.types.ts'
import { warningReporter } from './warning-reporter.ts'

let current: CurrentConfig | undefined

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
 * replaces all options, for the renders that start afterwards. A framework
 * also runs the files of a page on the server: set up the browser only where
 * `typeof document !== 'undefined'`, or it replaces the setup of the server.
 */
export function configurePdf(config: PdfConfig): void {
    if (
        typeof config !== 'function' &&
        (typeof config !== 'object' || config === null || 'then' in config)
    )
        throw new TypeError(
            'configurePdf() takes the options of createEngine(), or a function that returns them, such as async () => ({ fonts: [await readFile(…)] })',
        )
    current = { config }
}

/** The configuration, a new value after every call of `configurePdf()`. */
export function pdfConfig(): CurrentConfig | undefined {
    return current
}

/**
 * Creates an engine with the options of `config`: at once, or as soon as its
 * function has returned them.
 */
export function openConfigured<
    Engine extends {
        readonly themeWarnings: readonly RenderWarning[]
        close(): Promise<void>
    },
>(
    setting: CurrentConfig | undefined,
    create: (options: EngineOptions | undefined) => Promise<Engine>,
): Promise<Engine> {
    async function open(options: EngineOptions | undefined): Promise<Engine> {
        const engine = await create(options)
        try {
            // Nobody can ask this engine for them.
            warningReporter(options?.onWarning)(undefined)?.(
                engine.themeWarnings,
            )
        } catch (error) {
            void engine.close()
            throw error
        }
        return engine
    }
    const config = setting?.config
    return typeof config === 'function'
        ? Promise.resolve().then(config).then(open)
        : open(config)
}
