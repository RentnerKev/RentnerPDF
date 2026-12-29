// Where the files in `wasm/pkg/` are, apart from the code that loads them: a
// page names them for its render worker without loading any engine code. The
// literal URLs keep the files visible to server file tracers; `@vite-ignore`
// keeps bundlers from copying them into client output (the Vite plugin adds
// them where they are used).
import { assetUrl } from '../engine/asset-base.ts'

/** The WebAssembly engine under `assetBaseUrl`, or the package's. */
export function engineModuleUrl(assetBaseUrl?: string): URL {
    return assetBaseUrl === undefined
        ? new URL(
              /* @vite-ignore */ './pkg/rentnerpdf_wasm_bg.wasm',
              import.meta.url,
          )
        : assetUrl('wasm/pkg/rentnerpdf_wasm_bg.wasm', assetBaseUrl)
}

/** The script of the package's render worker, found in the same way. */
export function renderWorkerUrl(assetBaseUrl?: string): URL {
    return assetBaseUrl === undefined
        ? new URL(
              /* @vite-ignore */ './pkg/rentnerpdf_worker.js',
              import.meta.url,
          )
        : assetUrl('wasm/pkg/rentnerpdf_worker.js', assetBaseUrl)
}
