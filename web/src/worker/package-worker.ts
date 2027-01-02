// The page's side of the render worker that the package brings, for
// `createWorkerEngine()` without `worker`.
import { resolveLocationUrl } from '../engine/asset-base.ts'
import { defaultFontUrls } from '../engine/default-font-urls.ts'
import {
    browserModuleUrl,
    dictionaryUrls,
    renderWorkerUrl,
} from '../wasm/file-urls.ts'
import type { StartedWorker } from './Types/connection.types.ts'
import type { RenderWorkerPort } from './Types/worker-engine.types.ts'

/** The whole URL: Turbopack leaves the origin out of those that it writes. */
function absolute(url: URL): string {
    return resolveLocationUrl(url.href)
}

/**
 * Starts the worker of the package and names the files that it loads:
 * bundlers rename files, so the worker cannot find them next to its script.
 */
export function startPackageWorker(
    assetBaseUrl: string | undefined,
): StartedWorker {
    const { Worker } = globalThis as {
        readonly Worker?: new (
            url: URL,
            options: { type: 'module' },
        ) => RenderWorkerPort
    }
    if (Worker === undefined)
        throw new TypeError(
            'createWorkerEngine() renders in a Web Worker, which only browsers have. On a server, use render() or createEngine().',
        )
    // Vite takes a literal `new Worker(new URL(…))` for a worker of the
    // application and adds it to every client bundle, used or not. The URL
    // therefore comes from another module.
    const script = renderWorkerUrl(assetBaseUrl)
    return {
        port: new Worker(script, { type: 'module' }),
        files: {
            module: absolute(browserModuleUrl(assetBaseUrl)),
            dictionaries: dictionaryUrls(assetBaseUrl).map(absolute),
            fonts: defaultFontUrls(assetBaseUrl).map(absolute),
        },
        missing: `cannot load the render worker from ${absolute(script)}. With Vite, add rentnerPdf() from '@rentnerkev/pdf/vite' to the plugins. Where the bundler does not serve the engine files, copy them and pass assetBaseUrl (usage guide, "Browser assets").`,
    }
}
