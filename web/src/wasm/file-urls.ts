// Where the files in `wasm/pkg/` are, apart from the code that loads them: a
// page names them for its render worker without loading any engine code. The
// literal URLs keep the files visible to server file tracers; `@vite-ignore`
// keeps bundlers from copying them into client output (the Vite plugin adds
// them where they are used).
import { assetUrl } from '../engine/asset-base.ts'
import { dictionaryFiles } from './dictionaries.ts'

/**
 * The engine of the package's render worker under `assetBaseUrl`, or next to
 * this module.
 */
export function browserModuleUrl(assetBaseUrl?: string): URL {
    return assetBaseUrl === undefined
        ? new URL(
              /* @vite-ignore */ './pkg/rentnerpdf_browser.wasm',
              import.meta.url,
          )
        : assetUrl('wasm/pkg/rentnerpdf_browser.wasm', assetBaseUrl)
}

/** The dictionaries of that engine, in the order of `dictionaryFiles`. */
export function dictionaryUrls(assetBaseUrl?: string): URL[] {
    return assetBaseUrl === undefined
        ? [
              new URL(
                  /* @vite-ignore */ './pkg/rentnerpdf_dictionary_thai.bin',
                  import.meta.url,
              ),
              new URL(
                  /* @vite-ignore */ './pkg/rentnerpdf_dictionary_lao.bin',
                  import.meta.url,
              ),
              new URL(
                  /* @vite-ignore */ './pkg/rentnerpdf_dictionary_khmer.bin',
                  import.meta.url,
              ),
              new URL(
                  /* @vite-ignore */ './pkg/rentnerpdf_dictionary_myanmar.bin',
                  import.meta.url,
              ),
          ]
        : dictionaryFiles.map((name) =>
              assetUrl(`wasm/pkg/${name}`, assetBaseUrl),
          )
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
