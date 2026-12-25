// `src/server/pdf-engine.ts` of the TanStack Start recipe: the theme read
// from the CSS file at run time.

// #region engine
import { createEngine, type Engine } from '@rentnerkev/pdf'
import { themeFromCssFile } from '@rentnerkev/pdf/node'

let engine: Promise<Engine> | undefined

// One engine per server process, created on first use.
export function pdfEngine(): Promise<Engine> {
    return (engine ??= themeFromCssFile('src/styles.css').then((theme) =>
        createEngine({ theme }),
    ))
}
// #endregion engine
