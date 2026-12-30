// `pdf.config.ts` of docs/usage.md for an app that also renders in the
// browser. Type-checked only: it would change the engine that the other
// snippets share.

// #region config
import { configurePdf } from '@rentnerkev/pdf'

configurePdf({
    fonts: ['fonts/Brand.ttf'],
    theme: { '--color-brand': '#0f766e' },
    browser: { fonts: ['/fonts/Brand.woff2'] },
})
// #endregion config
