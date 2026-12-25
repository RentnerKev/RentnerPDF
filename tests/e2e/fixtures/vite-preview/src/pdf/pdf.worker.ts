// The render worker: the WebAssembly engine from the package root, loaded
// from `assetBaseUrl`, which the page passes with its first request.
import { serveRenderWorker } from '@rentnerkev/pdf'

serveRenderWorker()
