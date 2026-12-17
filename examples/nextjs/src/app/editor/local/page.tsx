'use client'

import { InvoiceEditor } from '@/features/invoice-editor'
import { renderInBrowser } from '@/pdf/render-in-browser'

export default function LocalEditorPage() {
    return <InvoiceEditor render={renderInBrowser} />
}
