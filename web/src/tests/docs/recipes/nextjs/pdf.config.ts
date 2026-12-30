// `pdf.config.ts` of docs/recipes/nextjs.md. Type-checked only: it would
// change the engine that the other snippets share.

// #region config
import { configurePdf } from '@rentnerkev/pdf'

configurePdf({
    fonts: ['public/fonts/Brand.woff2'],
    browser: { fonts: ['/fonts/Brand.woff2'] },
})
// #endregion config
