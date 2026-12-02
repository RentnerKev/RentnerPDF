// Run by restart.test.ts in a process of its own: a real trap in the
// WebAssembly module, which every WASM engine of the realm shares, and the
// renders after it. Prints the outcome as JSON.
import { createWasmBackend } from '../../engine/backends/wasm.ts'
import type {
    Backend,
    BackendOptions,
    EncodedDocument,
} from '../../engine/Types/backend.ts'
import { loadWasmBinding } from '../../wasm/loader.ts'
import { fixture, notoSans } from '../fixtures.ts'

const binding = await loadWasmBinding()
// The raw exports of the instance: a slice outside its memory makes the
// module trap for real ("memory access out of bounds").
const exports = await binding.default()
let trapNext = false

class TrappingEngine extends binding.Engine {
    override render(
        input: Uint8Array | number[],
        assets?: Uint8Array[] | null,
    ): Uint8Array {
        if (trapNext) {
            trapNext = false
            exports.markupDebugPaths(0xffff_0000, 16)
        }
        return super.render(input, assets)
    }
}

const options: BackendOptions = {
    fonts: [notoSans],
    defaultFonts: [],
    // Unknown classes fail: `text-brand` needs the theme.
    strict: true,
    imageCacheBytes: undefined,
    theme: {
        stylesheets: [],
        variables: [['--color-brand', '#0f766e']],
        rootFontSize: undefined,
    },
}

const hebrew = fixture('fonts/NotoSansHebrew-Regular.ttf')
const ir = new TextEncoder().encode(
    JSON.stringify({
        v: 1,
        pages: [
            {
                children: [
                    { t: 'text', className: 'text-brand', text: 'Rechnung' },
                    { t: 'text', text: 'שלום' },
                ],
            },
        ],
    }),
)
const document: EncodedDocument = { ir, assets: [] }

const prepare = (backend: Backend) => {
    // A font registered after creation must be there after a restart too.
    backend.registerFont(hebrew)
    return backend
}

const trapping = prepare(
    createWasmBackend({ ...binding, Engine: TrappingEngine }, options),
)
const other = prepare(createWasmBackend(binding, options))
const before = await trapping.render(document)
const same = (pdf: Uint8Array) =>
    pdf.length === before.length && pdf.every((byte, at) => byte === before[at])

trapNext = true
const failure = await trapping.render(document).then(
    () => 'rendered',
    (error: unknown) => (error instanceof Error ? error.message : 'unknown'),
)
// The glue's init hands out the exports of the current instance.
const replaced = (await binding.default()) !== exports
const after = await trapping.render(document)
const otherAfter = await other.render(document)
const fresh = prepare(createWasmBackend(binding, options))
const freshPdf = await fresh.render(document)
for (const backend of [trapping, other, fresh]) backend.close()

console.log(
    JSON.stringify({
        failure,
        replaced,
        afterIsSame: same(after),
        otherIsSame: same(otherAfter),
        freshIsSame: same(freshPdf),
    }),
)
