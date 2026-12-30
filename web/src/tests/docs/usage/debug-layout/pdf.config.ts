// `debugLayout` for all renders in docs/usage.md. Type-checked only: it would
// change the engine that the other snippets share.

// #region config
import { configurePdf } from '@rentnerkev/pdf'

configurePdf({ debugLayout: process.env.PDF_LAYOUT === '1' })
// #endregion config
