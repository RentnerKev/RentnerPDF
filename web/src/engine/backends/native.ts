import type { NativeTheme } from '../../native/binding.generated.js'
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
 * The native engine: renders off the event loop on the libuv thread pool;
 * `renderSync` renders on the calling thread.
 */
export function createNativeBackend(
    binding: NativeBinding,
    { fonts, defaultFonts, strict, imageCacheBytes, theme }: BackendOptions,
): Backend {
    const native = new binding.NativeEngine([...fonts], [...defaultFonts], {
        strict,
        imageCacheBytes,
        ...(theme === undefined ? {} : { theme: nativeTheme(theme) }),
    })
    return {
        name: 'native',
        themeWarnings: native.themeWarnings(),
        render: ({ ir, assets }) => native.render(ir, assets),
        renderDetailed: ({ ir, assets }) => native.renderDetailed(ir, assets),
        renderSync: ({ ir, assets }) => native.renderSync(ir, assets),
        renderMarkup: ({ markup, assets, channel }) =>
            native.renderMarkup(markup, assets, channel),
        renderMarkupDetailed: ({ markup, assets, channel }) =>
            native.renderMarkupDetailed(markup, assets, channel),
        markupDebugPaths: (markup) => binding.markupDebugPaths(markup),
    }
}
