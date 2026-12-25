// `@rentnerkev/pdf/worker`: an alias of the render worker exports of the
// package root, kept in 1.x. The WebAssembly engine in a Web Worker for
// browsers (concurrency model in 04 – Architecture). `createWorkerEngine`
// runs on the page, `serveRenderWorker` inside the worker module. Neither
// touches browser APIs when the module loads. The entry and its protocol
// are experimental: exempt from SemVer in 1.x until promoted.
export { createWorkerEngine } from './worker/client.ts'
export { serveRenderWorker } from './worker/serve.ts'
export type {
    RenderWorkerEvent,
    RenderWorkerPort,
    WorkerEngine,
    WorkerEngineOptions,
} from './worker/Types/worker-engine.types.ts'
