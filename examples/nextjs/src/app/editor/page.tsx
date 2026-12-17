'use client'

import { InvoiceEditor } from '@/features/invoice-editor'
import { renderOnServer } from '@/pdf/render-on-server'

export default function EditorPage() {
    return <InvoiceEditor render={renderOnServer} />
}
