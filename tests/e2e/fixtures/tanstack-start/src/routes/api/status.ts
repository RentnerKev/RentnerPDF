import { createFileRoute } from '@tanstack/react-router'
import { serviceStatus } from '../../server/service-status.ts'

/** A server route that has nothing to do with a PDF. */
export const Route = createFileRoute('/api/status')({
    server: { handlers: { GET: () => Response.json(serviceStatus()) } },
})
