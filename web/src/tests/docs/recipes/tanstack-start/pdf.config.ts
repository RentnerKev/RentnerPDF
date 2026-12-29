// `src/pdf.config.ts` of the TanStack Start recipe: the theme read from the
// CSS file at run time.

// #region config
import { configurePdf } from '@rentnerkev/pdf'
import { themeFromCssFile } from '@rentnerkev/pdf/node'

// The engine starts with the first render, and all renders share it.
configurePdf(async () => ({
    theme: await themeFromCssFile('src/styles.css'),
}))
// #endregion config
