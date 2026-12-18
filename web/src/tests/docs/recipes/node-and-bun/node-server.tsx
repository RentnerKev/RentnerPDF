// The `node:http` server of the Node.js and Bun recipe. Type-checked only:
// importing it would start a server.

// #region server
import { createServer } from 'node:http'
import { engine } from './pdf/engine.ts'
import { Invoice } from './pdf/invoice.tsx'

createServer(async (request, response) => {
    if (request.url !== '/invoice.pdf') return response.writeHead(404).end()
    const pdf = await engine.render(<Invoice number="RE-2026-0042" />)
    response
        .writeHead(200, {
            'content-type': 'application/pdf',
            'content-length': pdf.byteLength,
        })
        .end(pdf)
}).listen(3000)
// #endregion server
