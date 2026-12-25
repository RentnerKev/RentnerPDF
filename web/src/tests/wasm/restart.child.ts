// Run by restart.test.ts in a process of its own. Inject a real WebAssembly
// trap and check every engine after the shared binding is replaced.
import { createWasmBackend } from '../../engine/backends/wasm.ts'
import type {
    Backend,
    BackendOptions,
    EncodedDocument,
} from '../../engine/Types/backend.types.ts'
import { loadWasmBinding } from '../../wasm/loader.ts'
import { fixture, notoSans } from '../fixtures.ts'

const binding = await loadWasmBinding()
const exports = await binding.default()
// A standalone module with one exported function whose body is `unreachable`.
const trapModule = new WebAssembly.Module(
    new Uint8Array([
        0x00,
        0x61,
        0x73,
        0x6d,
        0x01,
        0x00,
        0x00,
        0x00, // WASM header
        0x01,
        0x04,
        0x01,
        0x60,
        0x00,
        0x00, // type: () -> ()
        0x03,
        0x02,
        0x01,
        0x00, // one function
        0x07,
        0x08,
        0x01,
        0x04,
        0x74,
        0x72,
        0x61,
        0x70,
        0x00,
        0x00, // export: trap
        0x0a,
        0x05,
        0x01,
        0x03,
        0x00,
        0x00,
        0x0b, // function body
    ]),
)
const trap = new WebAssembly.Instance(trapModule).exports.trap as () => never
let trapNext = false

class TrappingEngine extends binding.Engine {
    static override withFonts(
        ...args: Parameters<typeof binding.Engine.withFonts>
    ) {
        const engine = binding.Engine.withFonts(...args)
        const render = engine.render.bind(engine)
        engine.render = (lengths, buffers) =>
            render(lengths, {
                read(index) {
                    if (trapNext) {
                        trapNext = false
                        trap()
                    }
                    return buffers.read(index)
                },
            })
        return engine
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

function prepare(backend: Backend) {
    // A font registered after creation must be there after a restart too.
    backend.registerFont(hebrew)
    return backend
}

const trapping = prepare(
    createWasmBackend({ ...binding, Engine: TrappingEngine }, options),
)
const other = prepare(createWasmBackend(binding, options))
const before = await trapping.render(document)
function same(pdf: Uint8Array) {
    return (
        pdf.length === before.length &&
        pdf.every((byte, at) => byte === before[at])
    )
}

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
