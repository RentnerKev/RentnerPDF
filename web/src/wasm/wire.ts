const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })

/** Encodes control values for ABI v1. The input and asset bytes travel separately. */
export class WireWriter {
    #buffer = new Uint8Array(128)
    #view = new DataView(this.#buffer.buffer)
    #offset = 0

    #reserve(length: number): number {
        const offset = this.#offset
        this.#offset += length
        if (this.#offset > this.#buffer.byteLength) {
            const buffer = new Uint8Array(
                Math.max(this.#buffer.byteLength * 2, this.#offset),
            )
            buffer.set(this.#buffer)
            this.#buffer = buffer
            this.#view = new DataView(buffer.buffer)
        }
        return offset
    }

    bool(value: boolean): void {
        const offset = this.#reserve(1)
        this.#view.setUint8(offset, Number(value))
    }

    u32(value: number): void {
        const offset = this.#reserve(4)
        this.#view.setUint32(offset, value, true)
    }

    f64(value: number): void {
        const offset = this.#reserve(8)
        this.#view.setFloat64(offset, value, true)
    }

    string(value: string): void {
        const bytes = encoder.encode(value)
        this.u32(bytes.byteLength)
        const offset = this.#reserve(bytes.byteLength)
        this.#buffer.set(bytes, offset)
    }

    optional<T>(value: T | null | undefined, write: (value: T) => void): void {
        const present = value !== undefined && value !== null
        this.bool(present)
        if (present) write(value)
    }

    bytes(): Uint8Array<ArrayBuffer> {
        return this.#buffer.subarray(0, this.#offset)
    }
}

export class WireReader {
    readonly #view: DataView<ArrayBuffer>
    #offset = 0

    constructor(bytes: Uint8Array<ArrayBuffer>) {
        this.#view = new DataView(
            bytes.buffer,
            bytes.byteOffset,
            bytes.byteLength,
        )
    }

    hasRemaining(): boolean {
        return this.#offset < this.#view.byteLength
    }

    #advance(length: number): number {
        const offset = this.#offset
        this.#offset += length
        return offset
    }

    u32(): number {
        return this.#view.getUint32(this.#advance(4), true)
    }

    f64(): number {
        return this.#view.getFloat64(this.#advance(8), true)
    }

    string(): string {
        const length = this.u32()
        const offset = this.#advance(length)
        if (this.#offset > this.#view.byteLength) {
            throw new RangeError('truncated RentnerPDF WebAssembly result')
        }
        return decoder.decode(
            new Uint8Array(
                this.#view.buffer,
                this.#view.byteOffset + offset,
                length,
            ),
        )
    }

    optionalString(): string | undefined {
        return this.#view.getUint8(this.#advance(1)) === 0
            ? undefined
            : this.string()
    }

    pairs(): string[] {
        const values: string[] = []
        const count = this.u32()
        for (let index = 0; index < count; index++) {
            values.push(this.string(), this.string())
        }
        return values
    }
}

/** A structured error from the engine, with its values owned by JavaScript. */
export class EngineFailure {
    readonly #details: string[]

    private constructor(
        readonly code: string,
        readonly message: string,
        readonly path: string | undefined,
        readonly display: string,
        details: string[],
    ) {
        this.#details = details
    }

    static read(reader: WireReader): EngineFailure {
        return new EngineFailure(
            reader.string(),
            reader.string(),
            reader.optionalString(),
            reader.string(),
            reader.pairs(),
        )
    }

    static invalidDocument(message: string): EngineFailure {
        const code = 'INVALID_DOCUMENT'
        return new EngineFailure(
            code,
            message,
            undefined,
            `${code}: ${message}`,
            [],
        )
    }

    details(): string[] {
        return this.#details.slice()
    }

    free(): void {
        // The error owns no WebAssembly memory.
    }

    [Symbol.dispose](): void {
        this.free()
    }
}
