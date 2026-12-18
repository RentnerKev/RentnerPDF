import { createFileRoute } from '@tanstack/react-router'
import { SampleViewer } from '../features/sample-viewer/index.tsx'

// The server renders the viewer's frame; the browser opens the PDF.
export const Route = createFileRoute('/viewer')({ component: SampleViewer })
