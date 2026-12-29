import type {
    NativeCancelToken,
    NativeTheme,
} from '../../native/binding.generated.js'
import { assertIrVersion } from '../../ir/version.ts'
import type { NativeBinding } from '../../native/Types/loader.types.ts'
import type { BackendTheme } from '../../theme/Types/theme.types.ts'
import { subscribeAbort } from '../abort.ts'
import { encryptionSeed } from '../encryption.ts'
import type {
    Backend,
    BackendOptions,
    BackendProgress,
    EncodedDocument,
    EncodedMarkup,
} from '../Types/backend.types.ts'

function nativeTheme({
    stylesheets,
    variables,
    rootFontSize,
}: BackendTheme): NativeTheme {
    return {
        stylesheets: stylesheets.map(({ css, scopes, source }) => ({
            css,
            scopes: [...scopes],
            ...(source === undefined ? {} : { source }),
        })),
        variables: variables.map(([name, value]) => ({ name, value })),
        ...(rootFontSize === undefined ? {} : { rootFontSize }),
    }
}

/**
 * The native engine: renders off the event loop on the engine's own render
 * threads (at most `threads` at a time); `renderSync` renders on the
 * calling thread. A signal cancels a render through a cancel token: the
 * engine stops at its next page or paragraph, or at once when the render
 * still waits for a thread. Progress arrives on the event loop, throttled
 * by the addon, and a render's last update before its promise settles.
 */
export function createNativeBackend(
    binding: NativeBinding,
    { fonts, defaultFonts, theme, ...options }: BackendOptions,
    closeSignal?: AbortSignal,
): Backend {
    assertIrVersion('native', binding.irVersion())
    const native = new binding.NativeEngine([...fonts], [...defaultFonts], {
        ...options,
        ...(theme === undefined ? {} : { theme: nativeTheme(theme) }),
    })
    function tokenFor(signal: AbortSignal) {
        const token = new binding.NativeCancelToken()
        return { token, cleanup: subscribeAbort(signal, () => token.cancel()) }
    }
    const closeToken = closeSignal && tokenFor(closeSignal).token
    function cancellable<T, R>(
        run: (
            input: T,
            token: NativeCancelToken | undefined,
            progress: BackendProgress | undefined,
        ) => Promise<R>,
    ) {
        return (
            input: T,
            signal?: AbortSignal,
            progress?: BackendProgress,
        ): Promise<R> => {
            if (signal === undefined || signal === closeSignal) {
                return run(input, closeToken, progress)
            }
            const { token, cleanup } = tokenFor(signal)
            try {
                return run(input, token, progress).finally(cleanup)
            } catch (error) {
                cleanup()
                throw error
            }
        }
    }
    return {
        name: 'native',
        version: binding.engineVersion(),
        themeWarnings: native.themeWarnings(),
        threads: native.threads,
        render: cancellable(
            ({ ir, assets }: EncodedDocument, token, progress) =>
                native.render(ir, assets, token, progress),
        ),
        renderDetailed: cancellable(
            ({ ir, assets }: EncodedDocument, token, progress) =>
                native.renderDetailed(ir, assets, token, progress),
        ),
        renderSync: ({ ir, assets }) => native.renderSync(ir, assets),
        renderDetailedSync: ({ ir, assets }) =>
            native.renderDetailedSync(ir, assets),
        renderMarkup: cancellable(
            ({ markup, assets, channel }: EncodedMarkup, token, progress) =>
                native.renderMarkup(markup, assets, channel, token, progress),
        ),
        renderMarkupDetailed: cancellable(
            ({ markup, assets, channel }: EncodedMarkup, token, progress) =>
                native.renderMarkupDetailed(
                    markup,
                    assets,
                    channel,
                    token,
                    progress,
                ),
        ),
        renderPreview: ({ ir, assets }, request, signal, progress) =>
            cancellable((_: void, token) =>
                native.renderPreview(ir, assets, request, token, progress),
            )(undefined, signal),
        renderMarkupPreview: (
            { markup, assets, channel },
            request,
            signal,
            progress,
        ) =>
            cancellable((_: void, token) =>
                native.renderMarkupPreview(
                    markup,
                    assets,
                    channel,
                    request,
                    token,
                    progress,
                ),
            )(undefined, signal),
        exportPages: (source, pages, signal) =>
            cancellable((_: void, token) =>
                native.exportPages(source, pages, token),
            )(undefined, signal),
        mergePdfs: (sources, parts, signal) =>
            cancellable((_: void, token) =>
                native.mergePdfs(sources, parts, token),
            )(undefined, signal),
        encryptPdf: (source, encryption, signal) =>
            cancellable((_: void, token) =>
                native.encryptPdf(
                    source,
                    encryption.userPassword,
                    encryption.ownerPassword,
                    encryption.permissions,
                    encryptionSeed(),
                    token,
                ),
            )(undefined, signal),
        encryptPdfSync: (source, encryption) =>
            native.encryptPdfSync(
                source,
                encryption.userPassword,
                encryption.ownerPassword,
                encryption.permissions,
                encryptionSeed(),
            ),
        getInvoiceFile: (source, signal) =>
            cancellable((_: void, token) =>
                native.getInvoiceFile(source, token),
            )(undefined, signal),
        validateXmlInvoice: (xml, limits, signal) =>
            cancellable((_: void, token) =>
                native.validateXmlInvoice(
                    xml,
                    limits.maxInputBytes,
                    limits.maxDepth,
                    limits.maxElements,
                    limits.maxAttributes,
                    token,
                ),
            )(undefined, signal),
        markupDebugPaths: (markup) => binding.markupDebugPaths(markup),
        stats: () => native.stats(),
        registerFont: (font) => native.registerFont(font),
        // Renders still on the render threads keep the engine alive until
        // they finish; the lifecycle calls this once they have settled.
        close: () => native.close(),
    }
}
