import { invoiceScenarioOf, sampleInvoice } from '../scenarios/invoice.ts'
import type {
    InvoiceData,
    InvoiceScenario,
} from '../scenarios/Types/scenario.types.ts'
import { sampleItems } from './invoice.ts'

function padded(value: number, length: number): string {
    return String(value).padStart(length, '0')
}

/**
 * Invoice `index` of an S8 batch: the S2 layout with its own number,
 * customer, quantities and prices, like a real billing run. Placeholder
 * data only; the same index always yields the same invoice.
 */
export function batchInvoice(index: number): InvoiceData {
    return {
        ...sampleInvoice,
        number: `RE-2026-${padded(index + 1, 5)}`,
        customerNumber: `K-${padded(10_000 + index, 5)}`,
        customer: {
            name: `Customer ${index + 1} GmbH`,
            street: `Placeholder Road ${(index % 200) + 1}`,
            city: `${padded(10_000 + ((index * 7_919) % 89_000), 5)} Demo Town`,
            country: 'Germany',
        },
        items: sampleItems(20, index),
    }
}

/**
 * The scenario of batch invoice `index`, built inside the measured loop
 * for every library alike (building it costs far less than a render);
 * `eInvoice` embeds its Factur-X XML.
 */
export function batchScenario(
    index: number,
    eInvoice = false,
): InvoiceScenario {
    const scenario = invoiceScenarioOf(batchInvoice(index))
    return eInvoice ? { ...scenario, eInvoice } : scenario
}

/**
 * A cheap check of every batch output: a PDF header and an end-of-file
 * marker in the last kilobyte. Sampled documents pass the full gate.
 */
export function looksLikePdf(bytes: Uint8Array): boolean {
    if (bytes.byteLength < 64) return false
    const decoder = new TextDecoder('latin1')
    const head = decoder.decode(bytes.subarray(0, 5))
    const tail = decoder.decode(bytes.subarray(-1024))
    return head === '%PDF-' && tail.includes('%%EOF')
}
