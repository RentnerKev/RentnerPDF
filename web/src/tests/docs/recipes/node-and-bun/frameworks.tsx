// The Express 5, Fastify 5 and Hono route handlers of the Node.js and Bun
// recipe. The recipe was checked against the real frameworks locally. Here
// `app` only collects the handlers so the test can call them, and `Reply` and
// `Context` have the shape of the framework calls the handlers make.
import { pdfResponse } from '@rentnerkev/pdf'
import { engine } from './pdf/engine.ts'
import { Invoice } from './pdf/invoice.tsx'

/** `response.type().send()` in Express 5, `reply.type().send()` in Fastify 5. */
export interface Reply {
    type(contentType: string): Reply
    send(body: Uint8Array): Reply
}

/** `c.req.raw` in Hono. */
export interface Context {
    readonly req: { readonly raw: Request }
}

export type Handler = (context: Context, reply: Reply) => Promise<unknown>

export const handlers: Handler[] = []

const app = {
    get(_path: string, handler: Handler): void {
        handlers.push(handler)
    },
}

// #region handlers
// Express 5
app.get('/invoice.pdf', async (_request, response) => {
    const pdf = await engine.render(<Invoice number="RE-2026-0042" />)
    response.type('application/pdf').send(pdf)
})

// Fastify 5
app.get('/invoice.pdf', async (_request, reply) => {
    const pdf = await engine.render(<Invoice number="RE-2026-0042" />)
    return reply.type('application/pdf').send(pdf)
})

// Hono (with @hono/node-server on Node.js; on Bun, export the app)
app.get('/invoice.pdf', (c) =>
    pdfResponse(c.req.raw, <Invoice number="RE-2026-0042" />, {
        engine,
        filename: 'RE-2026-0042.pdf',
    }),
)
// #endregion handlers
