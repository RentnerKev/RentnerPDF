// The full validation of the invoice XML that RentnerPDF writes, with the
// Rust rules of `validateXmlInvoice()`. Outputs check the basic rules of
// `validateInvoice()` on the input first; this checks the XML they wrote,
// once per invoice and syntax.
import { lastAssetBase } from '../engine/engine-asset-base.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import { invoiceProfileCache } from './profile-cache.ts'
import type { GeneratedInvoiceXml } from './Types/generated-xml.ts'
import type { InvoiceValidationLoadOptions } from './Types/invoice.ts'
import type {
    XmlInvoiceEngine,
    XmlInvoiceReadLimits,
} from './Types/xml-invoice-reader.ts'
import type {
    XmlInvoiceFinding,
    XmlInvoiceValidation,
} from './Types/xml-invoice-validation.ts'
import { readWithin } from './wasm-invoice-reader.ts'
import { wasmUrlOf, withUndefined } from './xml-invoice-engine.ts'
import {
    forgetXmlInvoiceEngine,
    readyXmlInvoiceEngine,
    xmlInvoiceEngine,
    xmlInvoiceEngineSync,
} from './xml-invoice-reader.ts'

/** The reader's limits for XML that RentnerPDF wrote: its size bounds them. */
const generatedLimits: XmlInvoiceReadLimits = {
    maxInputBytes: Number.POSITIVE_INFINITY,
    maxDepth: 64,
    maxElements: Number.POSITIVE_INFINITY,
    maxAttributes: Number.POSITIVE_INFINITY,
}

/**
 * Module URLs ('' for the package's own) that asynchronous outputs could
 * not load: they keep the basic rules without trying again, until
 * `loadInvoiceValidation()` succeeds.
 */
const unavailable = new Set<string>()

/**
 * @experimental Loads the full validation of the invoice XML that
 * RentnerPDF writes, the rules of `validateXmlInvoice()`, once per
 * JavaScript realm. Rejects if the module cannot load.
 *
 * Only browsers need it: there, `invoiceToXml()`, `renderSync()` and
 * `renderToIrSync()` check the full rules once it has resolved, and only
 * the basic rules of `validateInvoice()` before. Node.js, Bun and
 * Cloudflare Workers load the validation by themselves, and asynchronous
 * outputs such as `render()` load it in every runtime.
 */
export async function loadInvoiceValidation(
    options: InvoiceValidationLoadOptions = {},
): Promise<void> {
    await xmlInvoiceEngine(wasmUrlOf(options))
    unavailable.clear()
}

/** The findings of the generated XML with `engine`, kept for the invoice. */
function findingsWith(
    engine: XmlInvoiceEngine,
    generated: GeneratedInvoiceXml,
): readonly XmlInvoiceFinding[] {
    let json: string
    try {
        json = readWithin(engine.validate, generated.xml, generatedLimits)
    } catch (error) {
        forgetXmlInvoiceEngine(engine)
        throw error
    }
    const validation = JSON.parse(json) as XmlInvoiceValidation
    withUndefined(validation)
    if (validation.status !== 'valid' && validation.status !== 'invalid') {
        const reason =
            'message' in validation ? validation.message : validation.status
        throw new RentnerPdfError(
            'INTERNAL',
            `The validation cannot check the invoice XML that RentnerPDF wrote: ${reason}`,
        )
    }
    const cache = invoiceProfileCache(generated.invoice, generated.profile)
    if (cache !== undefined)
        (cache.findings ??= {})[generated.syntax] = validation.findings
    return validation.findings
}

/**
 * Throws `INVOICE_INVALID` for the first error among `findings`, with
 * every finding as JSON in `details.findings`.
 */
function assertNoErrors(findings: readonly XmlInvoiceFinding[]): undefined {
    const errors = findings.filter(({ severity }) => severity === 'error')
    const [first] = errors
    if (first === undefined) return undefined
    const more = errors.length > 1 ? ` (and ${errors.length - 1} more)` : ''
    throw new RentnerPdfError(
        'INVOICE_INVALID',
        `The invoice XML breaks ${first.rule}: ${first.message}${more}`,
        undefined,
        {
            details: {
                rule: first.rule,
                validation: 'full',
                findings: JSON.stringify(findings),
            },
        },
    )
}

/**
 * An engine for an asynchronous output, from under the `assetBaseUrl` of
 * the engines, or undefined if none loads.
 */
async function outputEngine(): Promise<XmlInvoiceEngine | undefined> {
    const url = wasmUrlOf({ assetBaseUrl: lastAssetBase() })
    const key = url?.href ?? ''
    if (unavailable.has(key)) return undefined
    try {
        return await xmlInvoiceEngine(url)
    } catch {
        // Without the module, as on a page whose policy forbids WebAssembly,
        // the basic rules that the output checked stand.
        unavailable.add(key)
        return undefined
    }
}

/**
 * Checks XML that an output wrote with the full rules and throws or
 * rejects with `INVOICE_INVALID` if it breaks one. A synchronous output
 * checks at once with an engine that is loaded or loads at once, and keeps
 * the basic rules without one; an asynchronous output gets a promise while
 * the engine loads.
 */
export function checkGeneratedXml(
    generated: GeneratedInvoiceXml,
    sync: true,
): undefined
export function checkGeneratedXml(
    generated: GeneratedInvoiceXml,
    sync: boolean,
): Promise<void> | undefined
export function checkGeneratedXml(
    generated: GeneratedInvoiceXml,
    sync: boolean,
): Promise<void> | undefined {
    const known = invoiceProfileCache(generated.invoice, generated.profile)
        ?.findings?.[generated.syntax]
    if (known !== undefined) return assertNoErrors(known)
    const engine = sync ? xmlInvoiceEngineSync() : readyXmlInvoiceEngine()
    if (engine !== undefined)
        return assertNoErrors(findingsWith(engine, generated))
    if (sync) return undefined
    return outputEngine().then((loaded) =>
        loaded === undefined
            ? undefined
            : assertNoErrors(findingsWith(loaded, generated)),
    )
}
