// `configurePdf()`: the options of the engines that the package creates on
// its own, for `render()` and the others without `engine`, and for the worker
// of the components in the browser.
import { firstDiskFont } from './font-files.ts'
import { optionError, unknownOptions } from './option-names.ts'
import type { EngineOptions } from './Types/engine.types.ts'
import type { OptionTaker } from './Types/option-names.types.ts'
import type {
    CurrentConfig,
    PdfConfig,
    PdfSettings,
} from './Types/pdf-config.types.ts'
import type { RenderWarning } from './Types/render-result.types.ts'
import { warningReporter } from './warning-reporter.ts'

let current: CurrentConfig | undefined

function checkNames(taker: OptionTaker, options: object | undefined): void {
    const [unknown] = unknownOptions(taker, options)
    if (unknown !== undefined) throw optionError(taker, unknown)
}

/** Fails for everything that would have no effect; `expected` says what to pass. */
function checkSettings(settings: unknown, expected: string): void {
    if (
        typeof settings !== 'object' ||
        settings === null ||
        Array.isArray(settings) ||
        'then' in settings
    )
        throw new TypeError(expected)
    const { browser, cache }: PdfSettings = settings
    checkNames('configurePdf()', settings)
    checkNames('`browser`', browser)
    checkNames('`cache`', cache)
    checkNames('`cache`', browser?.cache)
}

/**
 * Sets fonts, the theme and other options once for all renders that get no
 * `engine`: `render()`, `renderToPdf()`, `pdfResponse()` and the others, and
 * `usePdf()`, `<PdfPreview>` and `<PdfDownload>` in the browser.
 *
 * ```ts
 * // pdf.config.ts
 * configurePdf({
 *     fonts: ['fonts/Brand.ttf'],
 *     theme: { '--color-brand': '#0f766e' },
 *     browser: { fonts: ['/fonts/Brand.woff2'] },
 * })
 * ```
 *
 * Call it outside of functions and components, in a file that is imported
 * where you render. The engine starts with the first render and reads the
 * fonts then. Another call replaces all options, for the renders that start
 * afterwards. In the browser, the options in `browser` win over the others;
 * `backend` and `threads` are only for the server.
 */
export function configurePdf(config: PdfConfig): void {
    if (typeof config !== 'function')
        checkSettings(
            config,
            "configurePdf() takes an object with options, such as { fonts: ['fonts/Brand.ttf'] }, or a function that returns one",
        )
    current = { config }
}

/** The configuration, a new value after every call of `configurePdf()`. */
export function pdfConfig(): CurrentConfig | undefined {
    return current
}

/**
 * The `assetBaseUrl` of the page in `configurePdf()`, for what needs no engine.
 * A function is not called for it: it may load fonts.
 */
export function pageAssetBaseUrl(): string | URL | undefined {
    const config = current?.config
    return typeof config === 'object'
        ? (config.browser?.assetBaseUrl ?? config.assetBaseUrl)
        : undefined
}

/** The options that a page has, which never asks a server for a file on its disk. */
function pageOptions({
    browser,
    backend: _backend,
    threads: _threads,
    ...options
}: PdfSettings): EngineOptions {
    const font =
        browser?.fonts === undefined ? firstDiskFont(options.fonts) : undefined
    if (font !== undefined)
        throw new TypeError(
            `${font.name} of configurePdf() is a file for the server, which a page cannot read (${font.place}). Name the fonts of the page, too: configurePdf({ fonts, browser: { fonts: ['/fonts/Brand.woff2'] } })`,
        )
    return { ...options, ...browser }
}

/**
 * Creates an engine with the options of `config`: at once, or as soon as its
 * function has returned them. `isPage` says that it is for a browser.
 */
export function openConfigured<
    Engine extends {
        readonly themeWarnings: readonly RenderWarning[]
        close(): Promise<void>
    },
>(
    setting: CurrentConfig | undefined,
    isPage: boolean,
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
    async function configured(config: PdfConfig): Promise<Engine> {
        let settings: PdfSettings
        if (typeof config === 'function') {
            settings = await Promise.resolve().then(config)
            checkSettings(
                settings,
                "The function of configurePdf() must return an object with options, as in () => ({ fonts: ['fonts/Brand.ttf'] })",
            )
        } else settings = config
        if (isPage) return open(pageOptions(settings))
        const { browser: _browser, ...options } = settings
        return open(options)
    }
    return setting === undefined ? open(undefined) : configured(setting.config)
}
