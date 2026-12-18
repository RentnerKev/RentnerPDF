import { createFileRoute } from '@tanstack/react-router'
import { InvoiceEditor } from '../../features/invoice-editor/index.tsx'
import { renderOnServer } from '../../pdf/render-on-server.ts'

export const Route = createFileRoute('/editor/')({
    component: () => <InvoiceEditor render={renderOnServer} />,
})
