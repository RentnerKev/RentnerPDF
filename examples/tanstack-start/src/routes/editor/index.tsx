import { createFileRoute } from '@tanstack/react-router'
import { InvoiceEditor } from '../../features/invoice-editor/index.tsx'

export const Route = createFileRoute('/editor/')({
    component: () => <InvoiceEditor render="/api/invoice-preview" />,
})
