// `pdf.config.ts` of docs/usage.md. Type-checked only: it would change the
// engine that the other snippets share.

// #region config
import { readFile } from 'node:fs/promises'
import { configurePdf } from '@rentnerkev/pdf'

configurePdf(async () => ({
    fonts: [
        await readFile('fonts/Brand-Regular.ttf'),
        await readFile('fonts/Brand-Bold.ttf'),
    ],
    theme: { '--color-brand': '#0f766e' },
}))
// #endregion config
