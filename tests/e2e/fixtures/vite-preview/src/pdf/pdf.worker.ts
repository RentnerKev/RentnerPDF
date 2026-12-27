// The render worker: the WebAssembly engine from the package root, with the
// files that the Vite plugin adds to the build.
import { serveRenderWorker } from '@rentnerkev/pdf'

serveRenderWorker()
