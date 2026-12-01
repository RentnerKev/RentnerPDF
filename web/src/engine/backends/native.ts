import type { NativeBinding } from '../../native/loader.ts'
import type { Backend, BackendOptions } from '../Types/backend.ts'

/**
 * The native engine: renders off the event loop on the libuv thread pool;
 * `renderSync` renders on the calling thread.
 */
export function createNativeBackend(
    binding: NativeBinding,
    { fonts, defaultFonts, strict, imageCacheBytes }: BackendOptions,
): Backend {
    const native = new binding.NativeEngine([...fonts], [...defaultFonts], {
        strict,
        imageCacheBytes,
    })
    return {
        name: 'native',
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
