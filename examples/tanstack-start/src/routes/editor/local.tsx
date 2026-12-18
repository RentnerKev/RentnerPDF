import { createFileRoute } from '@tanstack/react-router'
import { InvoiceEditor } from '../../features/invoice-editor/index.tsx'
import { renderInBrowser } from '../../pdf/render-in-browser.ts'

export const Route = createFileRoute('/editor/local')({
    component: () => <InvoiceEditor render={renderInBrowser} />,
})
