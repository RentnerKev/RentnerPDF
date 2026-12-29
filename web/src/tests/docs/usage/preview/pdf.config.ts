// `pdf.config.ts` of the browser in docs/usage.md. Type-checked only: Vite
// and Next.js give the font its URL.

// #region config
import { configurePdf } from '@rentnerkev/pdf'

configurePdf(async () => {
    const font = await fetch('/fonts/Brand.woff2')
    return {
        fonts: [await font.arrayBuffer()],
        theme: { '--color-brand': '#0f766e' },
    }
})
// #endregion config
