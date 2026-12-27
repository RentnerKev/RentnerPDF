'use client'

import { InvoiceEditor } from '@/features/invoice-editor'

export default function EditorPage() {
    return <InvoiceEditor render="/api/invoice-preview" />
}
