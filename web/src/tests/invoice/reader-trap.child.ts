// Run by reader-trap.test.ts in a process of its own: a fake compiled
// reader module that traps on demand stands in for the bundled one, so the
// readers of the other test files stay as they are.
import { readXmlInvoice } from '../../invoice/read-xml-invoice.ts'
import type { XmlInvoiceEngine } from '../../invoice/Types/xml-invoice-reader.types.ts'
import { invoiceWasmEngine } from '../../invoice/wasm-invoice-reader.ts'
import {
    readyXmlInvoiceEngine,
    useBundledInvoiceWasm,
    xmlInvoiceEngine,
    xmlInvoiceEngineSync,
} from '../../invoice/xml-invoice-reader.ts'

let instances = 0
let trapNext = false

/** The exports of a reader that writes its own number and traps on demand. */
function fakeExports() {
    const memory = new WebAssembly.Memory({ initial: 1 })
    const output = new TextEncoder().encode(`{"instance":${++instances}}`)
    function run() {
        if (trapNext) {
            trapNext = false
            throw new WebAssembly.RuntimeError('unreachable')
        }
        new Uint8Array(memory.buffer, 64, output.length).set(output)
        return 0
    }
    return {
        memory,
        rpdf_invoice_abi_version: () => 2,
        rpdf_invoice_input: () => 8,
        rpdf_invoice_read: run,
        rpdf_invoice_validate: run,
        rpdf_invoice_output_ptr: () => 64,
        rpdf_invoice_output_len: () => output.length,
        rpdf_invoice_release: () => undefined,
    }
}

Object.defineProperty(WebAssembly, 'instantiate', {
    value: async () => ({ exports: fakeExports() }),
})
Object.defineProperty(WebAssembly, 'Instance', {
    value: function Instance() {
        return { exports: fakeExports() }
    },
})
const compiled = {}
useBundledInvoiceWasm(compiled)

function read(engine: XmlInvoiceEngine | undefined) {
    return engine && JSON.parse(engine.read('<x/>', true, 1e6, 64, 1e6, 1e6))
}

const first = await xmlInvoiceEngine()
const before = await readXmlInvoice('<x/>')
trapNext = true
const trap = await readXmlInvoice('<x/>').then(
    () => 'no trap',
    (error: unknown) => (error as Error).name,
)
// Synchronous outputs, such as `invoiceToXml()`, take a new instance.
const readyAfterTrap = readyXmlInvoiceEngine()
const sync = xmlInvoiceEngineSync()
const second = await invoiceWasmEngine(compiled)
// An engine taken before the trap does not run its instance again but
// throws the error of the trap, and the newer engine under its key stays.
const again = (() => {
    try {
        return read(first)
    } catch (error) {
        return `${(error as Error).name}: ${(error as Error).message}`
    }
})()
const third = await invoiceWasmEngine(compiled)

process.stdout.write(
    JSON.stringify({
        before,
        trap,
        readyAfterTrap: readyAfterTrap === undefined,
        sync: read(sync),
        syncStays: readyXmlInvoiceEngine() === sync,
        second: read(second),
        again,
        keepsSecond: third === second,
        after: await readXmlInvoice('<x/>'),
    }),
)
