// Where the default fonts are, apart from the code that reads them: a page
// names the files for its render worker without loading any engine code.
import { assetUrl } from './asset-base.ts'

/**
 * The Noto Sans family bundled with the package (D-21), registered as default
 * fonts. The files ship next to the compiled code in `dist/fonts`, with their
 * license (`OFL.txt`) and sources (`sources.json`).
 */
export const defaultFontFiles = [
    'NotoSans-Regular.ttf',
    'NotoSans-Bold.ttf',
    'NotoSans-Italic.ttf',
    'NotoSans-BoldItalic.ttf',
] as const

/**
 * The fonts next to this module, in the order of `defaultFontFiles`. Literal
 * URLs keep them visible to server file tracers; `@vite-ignore` keeps bundlers
 * from copying them into client output (the Vite plugin adds them where they
 * are used).
 */
function bundledFontUrls(): URL[] {
    return [
        new URL(
            /* @vite-ignore */ '../fonts/NotoSans-Regular.ttf',
            import.meta.url,
        ),
        new URL(
            /* @vite-ignore */ '../fonts/NotoSans-Bold.ttf',
            import.meta.url,
        ),
        new URL(
            /* @vite-ignore */ '../fonts/NotoSans-Italic.ttf',
            import.meta.url,
        ),
        new URL(
            /* @vite-ignore */ '../fonts/NotoSans-BoldItalic.ttf',
            import.meta.url,
        ),
    ]
}

/** The fonts in the `fonts/` directory under `assetBaseUrl`, or the package's. */
export function defaultFontUrls(assetBaseUrl: string | undefined): URL[] {
    return assetBaseUrl === undefined
        ? bundledFontUrls()
        : defaultFontFiles.map((name) =>
              assetUrl(`fonts/${name}`, assetBaseUrl),
          )
}
