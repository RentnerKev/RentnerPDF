// The `Bun.serve` server of the Node.js and Bun recipe. Type-checked only:
// importing it would start a server.

// #region server
import { engine } from './pdf/engine.ts'
import { Invoice } from './pdf/invoice.tsx'

Bun.serve({
    port: 3000,
    routes: {
        '/invoice.pdf': async () =>
            new Response(
                await engine.render(<Invoice number="RE-2026-0042" />),
                {
                    headers: { 'content-type': 'application/pdf' },
                },
            ),
    },
})
// #endregion server
