import { invoiceDocument } from '../pdf/invoice.tsx'
import { revisionColors } from './markers.ts'

export function viewerInvoice(large: boolean, revision = 0) {
    const color = revisionColors[revision % revisionColors.length]
    const marker = `#${color.map((value) => value.toString(16).padStart(2, '0')).join('')}`
    return invoiceDocument({
        number: `RE-2026-${String(revision + 1).padStart(4, '0')}`,
        customer: 'Example Ltd',
        items: large ? 1500 : 1,
        loadMs: 0,
        marker,
    })
}
