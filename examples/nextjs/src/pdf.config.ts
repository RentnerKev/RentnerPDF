import { configurePdf } from '@rentnerkev/pdf'

// Fonts, the theme and limits for every PDF that the server renders. The
// preview renders what a browser sends, so its documents have a limit.
configurePdf({ limits: { maxPages: 50 } })
