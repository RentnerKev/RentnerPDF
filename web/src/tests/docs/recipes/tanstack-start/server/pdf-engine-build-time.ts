// The engine of the TanStack Start recipe with the theme read at build time,
// for a server that runs without the project's CSS files.

// #region engine
import { createEngine, themeFromCss, type Engine } from '@rentnerkev/pdf'
import appCss from '../styles.css?raw'

let engine: Promise<Engine> | undefined

export function pdfEngine(): Promise<Engine> {
    return (engine ??= createEngine({
        theme: themeFromCss(appCss, { source: 'src/styles.css' }),
    }))
}
// #endregion engine
