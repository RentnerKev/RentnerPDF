// The configuration of the TanStack Start recipe with the theme read at build
// time, for a server that runs without the project's CSS files.

// #region config
import { configurePdf, themeFromCss } from '@rentnerkev/pdf'
import appCss from './styles.css?raw'

configurePdf({ theme: themeFromCss(appCss, { source: 'src/styles.css' }) })
// #endregion config
