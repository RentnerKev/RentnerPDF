import type {
    NativeCancelToken,
    NativeTheme,
} from '../../native/binding.generated.js'
import { assertIrVersion } from '../../ir/version.ts'
import type { NativeBinding } from '../../native/loader.ts'
import type { BackendTheme } from '../../theme/Types/theme.ts'
import type { Backend, BackendOptions } from '../Types/backend.ts'

const nativeTheme = ({
    stylesheets,
    variables,
    rootFontSize,
}: BackendTheme): NativeTheme => ({
    stylesheets: stylesheets.map(({ css, scopes, source }) => ({
        css,
        scopes: [...scopes],
        ...(source === undefined ? {} : { source }),
    })),
    variables: variables.map(([name, value]) => ({ name, value })),
    ...(rootFontSize === undefined ? {} : { rootFontSize }),
})

/**
 * The native engine: renders off the event loop on the engine's own render
 * threads (at most `threads` at a time); `renderSync` renders on the
 * calling thread. A signal cancels a render through a cancel token: the
 * engine stops at its next page or paragraph, or at once when the render
 * still waits for a thread.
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
    let closeToken: NativeCancelToken | undefined
    if (closeSignal !== undefined) {
        const token = new binding.NativeCancelToken()
        const onClose = (): void => token.cancel()
        if (closeSignal.aborted) onClose()
        else closeSignal.addEventListener('abort', onClose, { once: true })
        closeToken = token
    }
    const cancellable = async <T>(
        signal: AbortSignal | undefined,
        run: (token: NativeCancelToken | undefined) => Promise<T>,
    ): Promise<T> => {
        if (signal === undefined || signal === closeSignal)
            return run(closeToken)
        const token = new binding.NativeCancelToken()
        const onAbort = (): void => token.cancel()
        if (signal.aborted) token.cancel()
        else signal.addEventListener('abort', onAbort, { once: true })
        try {
            return await run(token)
        } finally {
            signal.removeEventListener('abort', onAbort)
        }
    }
    return {
        name: 'native',
        version: binding.engineVersion(),
        themeWarnings: native.themeWarnings(),
        threads: native.threads,
        render: ({ ir, assets }, signal) =>
            cancellable(signal, (token) => native.render(ir, assets, token)),
        renderDetailed: ({ ir, assets }, signal) =>
            cancellable(signal, (token) =>
                native.renderDetailed(ir, assets, token),
            ),
        renderSync: ({ ir, assets }) => native.renderSync(ir, assets),
        renderMarkup: ({ markup, assets, channel }, signal) =>
            cancellable(signal, (token) =>
                native.renderMarkup(markup, assets, channel, token),
            ),
        renderMarkupDetailed: ({ markup, assets, channel }, signal) =>
            cancellable(signal, (token) =>
                native.renderMarkupDetailed(markup, assets, channel, token),
            ),
        markupDebugPaths: (markup) => binding.markupDebugPaths(markup),
        stats: () => native.stats(),
        registerFont: (font) => native.registerFont(font),
        // Renders still on the render threads keep the engine alive until
        // they finish; the lifecycle calls this once they have settled.
        close: () => native.close(),
    }
}
