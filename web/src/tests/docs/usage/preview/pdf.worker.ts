// pdf.worker.ts runs in the Web Worker and renders with WebAssembly.
import { serveRenderWorker } from '@rentnerkev/pdf/worker'

serveRenderWorker()
