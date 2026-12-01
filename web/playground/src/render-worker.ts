// The playground's render worker (lib/render-worker.js): the WebAssembly
// engine renders here, so the editor stays responsive during large renders.
import { serveRenderWorker } from '@rentnerkev/pdf/worker'

serveRenderWorker()
