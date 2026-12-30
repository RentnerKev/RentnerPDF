// `pdf.config.ts` of docs/usage.md. Type-checked only: it would change the
// engine that the other snippets share.

// #region config
import { configurePdf } from '@rentnerkev/pdf'

configurePdf({
    fonts: ['fonts/Brand-Regular.ttf', 'fonts/Brand-Bold.ttf'],
    theme: { '--color-brand': '#0f766e' },
})
// #endregion config
