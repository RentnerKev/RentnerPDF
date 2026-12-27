// The `Bun.serve` server of the Node.js and Bun recipe. Type-checked only:
// importing it would start a server.

// #region server
import { pdfResponse } from '@rentnerkev/pdf'
import { engine } from './pdf/engine.ts'
import { Invoice } from './pdf/invoice.tsx'

Bun.serve({
    port: 3000,
    routes: {
        '/invoice.pdf': (request) =>
            pdfResponse(request, <Invoice number="RE-2026-0042" />, {
                engine,
                filename: 'RE-2026-0042.pdf',
            }),
    },
})
// #endregion server
