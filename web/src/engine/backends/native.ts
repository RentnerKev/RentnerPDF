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
    }
}
