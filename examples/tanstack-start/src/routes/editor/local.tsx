import { createFileRoute } from '@tanstack/react-router'
import { InvoiceEditor } from '../../features/invoice-editor/index.tsx'

export const Route = createFileRoute('/editor/local')({
    component: () => <InvoiceEditor isLocal />,
})
