// `pdf.config.ts` of the browser in docs/usage.md. Type-checked only: Vite
// and Next.js give the font its URL.
declare const document: unknown

// #region config
import { configurePdf } from '@rentnerkev/pdf'

if (typeof document !== 'undefined')
    configurePdf(async () => {
        const font = await fetch('/fonts/Brand.woff2')
        if (!font.ok) throw new Error(`No font: status ${font.status}`)
        return {
            fonts: [await font.arrayBuffer()],
            theme: { '--color-brand': '#0f766e' },
        }
    })
// #endregion config
