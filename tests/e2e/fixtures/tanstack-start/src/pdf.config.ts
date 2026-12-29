import { configurePdf, themeFromCss } from '@rentnerkev/pdf'
// The app's tokens, read at build time: the server output needs no CSS files.
import appCss from './styles.css?raw'

export const theme = themeFromCss(appCss, { source: 'src/styles.css' })

// For the renders without an engine, as in the recipe.
configurePdf({ theme })
