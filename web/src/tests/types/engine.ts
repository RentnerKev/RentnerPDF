// Compile-time checks for the engine API of Phase 4 (tsconfig.type-tests.json).
import type {
    BatchRendered,
    BatchResult,
    DocumentInput,
    Engine,
    EngineOptions,
    EngineStats,
    Limits,
} from '../../index.ts'

type Equal<A, B> =
    (<T>() => T extends A ? 1 : 2) extends <T>() => T extends B ? 1 : 2
        ? true
        : false

declare const engine: Engine
declare const document: DocumentInput

export const options = {
    threads: 'auto',
    cache: { imageBytesMax: 0, shapedRunsMax: 1024 },
    limits: { maxPages: 500, maxImagePixels: Number.POSITIVE_INFINITY },
} satisfies EngineOptions

export const unlimited = { limits: 'unlimited' } satisfies EngineOptions

// @ts-expect-error: limits are known by name
export const typo: Limits = { maxPagez: 1 }

// A stream is a response body, as PDF bytes are.
export const response = (): Response =>
    new Response(
        engine.renderToStream(document, { signal: AbortSignal.timeout(1) }),
    )

export async function batches(): Promise<void> {
    for await (const item of engine.renderMany([document])) {
        const narrowed: true = true satisfies Equal<typeof item, BatchResult>
        if (item.ok) item.pdf satisfies Uint8Array
        else item.error satisfies unknown
        void narrowed
    }
    // With `stopOnError: true` the batch throws, so every item rendered.
    for await (const item of engine.renderMany([document], {
        stopOnError: true,
    })) {
        const narrowed: true = true satisfies Equal<typeof item, BatchRendered>
        item.pageCount satisfies number
        void narrowed
    }
}

export const stats = (): number => {
    const { shapedRunHits, rendersQueued } =
        engine.stats() satisfies EngineStats
    return shapedRunHits + rendersQueued
}
