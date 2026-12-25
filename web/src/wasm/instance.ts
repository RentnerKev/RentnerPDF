import type { BackendProgress } from '../engine/Types/backend.types.ts'
import { byteViewLength } from './values.ts'
import { EngineFailure, WireReader, type WireWriter } from './wire.ts'

/**
 * Supplies one fixed byte view at a time, in the order requested by the
 * engine, and receives a render's progress while it runs.
 */
export interface WasmBufferSource {
    read(index: number): Uint8Array
    readonly progress?: BackendProgress | undefined
}

export interface InitOutput {
    readonly memory: {
        readonly buffer: ArrayBuffer
        grow(pages: number): number
    }
    readonly rpdf_abi_version: () => number
    readonly rpdf_ir_version: () => number
    readonly rpdf_default_max_font_bytes: () => number
    readonly rpdf_request: (length: number) => number
    readonly rpdf_call: (operation: number, engine: number) => number
    readonly rpdf_result_ptr: (part: number) => number
    readonly rpdf_result_len: (part: number) => number
    readonly rpdf_release: () => void
    readonly rpdf_engine_drop: (handle: number) => void
}

type WasmBytes = ArrayBuffer | ArrayBufferView
type WasmImports = {
    rentnerpdf: {
        length: (index: number) => number
        copy: (index: number, pointer: number, length: number) => number
        progress: BackendProgress
    }
}

// Keep the runtime types internal so the declarations also work without lib.dom.
const wasm = (
    globalThis as unknown as {
        WebAssembly: {
            Module: new (bytes: WasmBytes) => object
            Instance: new (
                module: object,
                imports: WasmImports,
            ) => { exports: InitOutput }
            Memory: { prototype: InitOutput['memory'] }
            compile: (bytes: WasmBytes) => Promise<object>
            compileStreaming?: (response: Response) => Promise<object>
        }
    }
).WebAssembly

// The copy import may follow a user-supplied byte source callback. Use
// captured intrinsics to initialize the complete Rust allocation.
const ByteArray = Uint8Array
// eslint-disable-next-line @typescript-eslint/unbound-method -- called with the destination as its receiver
const copyBytes = Uint8Array.prototype.set
const apply = Reflect.apply
// eslint-disable-next-line @typescript-eslint/unbound-method -- invoked with the actual WebAssembly memory
const memoryBuffer = Object.getOwnPropertyDescriptor(
    wasm.Memory.prototype,
    'buffer',
)?.get as (this: InitOutput['memory']) => ArrayBuffer

export type InitInput = string | URL | Request | Response | WasmBytes | object

interface CallFrame {
    readonly buffers: WasmBufferSource | undefined
    cached?: { readonly index: number; readonly view: Uint8Array }
    failure?: { readonly thrown: unknown }
}

export class WasmInstance {
    readonly generation = Symbol('RentnerPDF WebAssembly instance')
    readonly module: object
    readonly exports: InitOutput
    #frame: CallFrame | undefined

    constructor(module: object) {
        this.module = module
        this.exports = new wasm.Instance(module, {
            rentnerpdf: {
                length: (index) => this.#readLength(index >>> 0),
                copy: (index, pointer, length) =>
                    this.#copy(index >>> 0, pointer >>> 0, length >>> 0),
                progress: (stage, page, pages, fraction) => {
                    this.#progress(stage >>> 0, page, pages, fraction)
                },
            },
        }).exports
        if (this.exports.rpdf_abi_version?.() !== 1) {
            throw new Error('incompatible RentnerPDF WebAssembly ABI version')
        }
    }

    assertIdle(): void {
        if (this.#frame !== undefined) {
            throw new Error('reentrant RentnerPDF WebAssembly call')
        }
    }

    #readLength(index: number): number {
        const frame = this.#frame
        if (frame?.buffers === undefined || frame.failure !== undefined)
            return -1
        try {
            const view = frame.buffers.read(index)
            const length = byteViewLength(view)
            frame.cached = { index, view }
            return length
        } catch (thrown) {
            frame.failure = { thrown }
            return -1
        }
    }

    #copy(index: number, pointer: number, length: number): number {
        const frame = this.#frame
        if (frame?.buffers === undefined || frame.failure !== undefined)
            return 1
        try {
            const cached = frame.cached
            frame.cached = undefined
            const view =
                cached?.index === index
                    ? cached.view
                    : frame.buffers.read(index)
            if (byteViewLength(view) !== length) {
                frame.failure = {
                    thrown: EngineFailure.invalidDocument(
                        'a render buffer changed size after validation',
                    ),
                }
                return 1
            }
            apply(copyBytes, this.#memory(pointer, length), [view])
            return 0
        } catch (thrown) {
            frame.failure = { thrown }
            return 1
        }
    }

    /** Engines of older versions never call it. */
    #progress(
        stage: number,
        page: number,
        pages: number,
        fraction: number,
    ): void {
        const frame = this.#frame
        if (frame?.buffers?.progress === undefined) return
        try {
            frame.buffers.progress(stage, page, pages, fraction)
        } catch {
            // A report never fails the render; reporters catch their own errors.
        }
    }

    #memory(pointer: number, length: number): Uint8Array<ArrayBuffer> {
        const buffer = apply(memoryBuffer, this.exports.memory, [])
        return new ByteArray(buffer, pointer, length)
    }

    #result(part: number): Uint8Array<ArrayBuffer> {
        return this.#memory(
            this.exports.rpdf_result_ptr(part) >>> 0,
            this.exports.rpdf_result_len(part) >>> 0,
        )
    }

    call<T>(
        operation: number,
        engine: number,
        request: WireWriter | undefined,
        buffers: WasmBufferSource | undefined,
        read: (result: (part: number) => Uint8Array<ArrayBuffer>) => T,
    ): T {
        this.assertIdle()
        const frame: CallFrame = { buffers }
        this.#frame = frame
        let release = false
        try {
            if (request !== undefined) {
                const bytes = request.bytes()
                const pointer =
                    this.exports.rpdf_request(bytes.byteLength) >>> 0
                release = true
                if (pointer === 0) {
                    throw new Error(
                        'cannot allocate a RentnerPDF WebAssembly request',
                    )
                }
                this.#memory(pointer, bytes.byteLength).set(bytes)
            }
            // A trap leaves the instance unusable. Let the backend reset it.
            release = false
            const status = this.exports.rpdf_call(operation, engine) >>> 0
            release = true
            if (frame.failure !== undefined) throw frame.failure.thrown
            if (status === 1)
                throw EngineFailure.read(new WireReader(this.#result(0)))
            if (status !== 0)
                throw new Error('RentnerPDF WebAssembly call unavailable')
            return read((part) => this.#result(part))
        } finally {
            this.#frame = undefined
            if (release) this.exports.rpdf_release()
        }
    }
}

export async function compile(source: InitInput): Promise<object> {
    if (source instanceof wasm.Module) return source
    if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) {
        return wasm.compile(source)
    }
    const response =
        source instanceof Response
            ? source
            : await fetch(source as string | URL | Request)
    if (!response.ok) {
        throw new Error(
            `cannot load RentnerPDF WebAssembly (${response.status})`,
        )
    }
    const mime = response.headers.get('Content-Type')
    if (
        mime?.split(';', 1)[0]?.trim().toLowerCase() === 'application/wasm' &&
        wasm.compileStreaming !== undefined
    ) {
        // The streaming API requires a canonical, parameter-free header.
        // The fetch layer has already performed its origin checks.
        const streamingResponse =
            mime === 'application/wasm'
                ? response
                : new Response(response.body, {
                      headers: { 'Content-Type': 'application/wasm' },
                  })
        return wasm.compileStreaming(streamingResponse)
    }
    return wasm.compile(await response.arrayBuffer())
}
