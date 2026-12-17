import { z } from 'zod'

// What the form edits. The preview route checks every draft with it, and the
// limits keep a request from asking for an endless document.
export const invoiceDraft = z.object({
    number: z.string().max(40),
    customer: z.string().max(200),
    items: z
        .array(
            z.object({
                description: z.string().max(500),
                quantity: z.int().min(0).max(10_000),
                unitCents: z.int().min(0).max(100_000_000),
            }),
        )
        .max(200),
})

export type InvoiceDraft = z.infer<typeof invoiceDraft>
