// The full validation of the invoice XML that RentnerPDF writes, with the
// Rust rules of `validateXmlInvoice()`. Outputs check the basic rules of
// `validateInvoice()` on the input first; this checks the XML they wrote,
// once per invoice and syntax.
import { subscribeAbort } from '../engine/abort.ts'
import { lastAssetBase } from '../engine/engine-asset-base.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import { invoiceProfileCache } from './profile-cache.ts'
import type {
    GeneratedInvoiceXml,
    InvoiceXmlCheck,
    PendingFindings,
} from './Types/generated-xml.types.ts'
import type { InvoiceValidationLoadOptions } from './Types/invoice.types.ts'
import type {
    XmlInvoiceEngine,
    XmlInvoiceReadLimits,
} from './Types/xml-invoice-reader.types.ts'
import type {
    XmlInvoiceFinding,
    XmlInvoiceValidation,
} from './Types/xml-invoice-validation.types.ts'
import { readWithin } from './wasm-invoice-reader.ts'
import { wasmUrlOf, withUndefined } from './xml-invoice-engine.ts'
import {
    readyXmlInvoiceEngine,
    xmlInvoiceEngine,
    xmlInvoiceEngineSync,
} from './xml-invoice-reader.ts'

/** The reader's limits for XML that RentnerPDF wrote: its size bounds them. */
function generatedLimits(): XmlInvoiceReadLimits {
    return {
        maxInputBytes: Number.POSITIVE_INFINITY,
        maxDepth: 64,
        maxElements: Number.POSITIVE_INFINITY,
        maxAttributes: Number.POSITIVE_INFINITY,
    }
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

/** The findings in the JSON of a validation, kept for the invoice. */
function keptFindings(
    json: string,
    generated: GeneratedInvoiceXml,
): readonly XmlInvoiceFinding[] {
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

/** The findings of the generated XML with `engine`, on this thread. */
function findingsWith(
    engine: XmlInvoiceEngine,
    generated: GeneratedInvoiceXml,
): readonly XmlInvoiceFinding[] {
    return keptFindings(
        // A trapped engine is not given again (see `readyXmlInvoiceEngine`).
        readWithin(engine.validate, generated.xml, generatedLimits()),
        generated,
    )
}

/**
 * Throws `INVOICE_INVALID` for the first error among `findings`. Its `issues`
 * are the errors with their paths in the XML, and `details.findings` has every
 * finding as JSON.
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
                issues: JSON.stringify(
                    errors.map(({ rule, path, message }) => ({
                        rule,
                        path,
                        message,
                    })),
                ),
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

/** The findings for asynchronous outputs that have to wait for them. */
async function laterFindings(
    generated: GeneratedInvoiceXml,
    validate: InvoiceXmlCheck['validate'],
    signal: AbortSignal | undefined,
): PendingFindings {
    if (validate !== undefined)
        return keptFindings(
            await validate(generated.xml, generatedLimits(), signal),
            generated,
        )
    const engine = await outputEngine()
    return engine && findingsWith(engine, generated)
}

/**
 * `laterFindings()` once for all outputs of the invoice that wait at the
 * same time with the same `validate`, so that none depends on the queue of
 * another engine; it is cancelled once every one of them has aborted. A
 * validation that fails is not kept: the next output tries again.
 */
function sharedFindings(
    generated: GeneratedInvoiceXml,
    { validate, signal }: InvoiceXmlCheck,
): PendingFindings {
    const { invoice, profile, syntax } = generated
    const cache = invoiceProfileCache(invoice, profile)
    if (cache === undefined) return laterFindings(generated, validate, signal)
    const running = (cache.pending ??= {})
    let current = running[syntax]
    if (current === undefined || current.validate !== validate) {
        const controller = new AbortController()
        function forget(): void {
            // Another validation may have taken the place of this one.
            if (running[syntax] === started) delete running[syntax]
        }
        const started = {
            validate,
            findings: laterFindings(
                generated,
                validate,
                controller.signal,
            ).finally(forget),
            cancel: () => {
                forget()
                controller.abort()
            },
            waiting: 0,
        }
        current = running[syntax] = started
    }
    const { findings, cancel } = current
    const shared = current
    shared.waiting += 1
    if (signal === undefined) return findings
    return findings.finally(
        subscribeAbort(signal, () => {
            shared.waiting -= 1
            if (shared.waiting === 0) cancel()
        }),
    )
}

/**
 * Checks XML that an output wrote with the full rules and throws or
 * rejects with `INVOICE_INVALID` if it breaks one. A synchronous output
 * checks at once with an engine that is loaded or loads at once, and keeps
 * the basic rules without one. An asynchronous output gets a promise while
 * `check.validate` runs on the threads of its engine; without it, the
 * output checks on this thread as soon as an engine for that has loaded.
 */
export function checkGeneratedXml(
    generated: GeneratedInvoiceXml,
    check: InvoiceXmlCheck & { readonly sync: true },
): undefined
export function checkGeneratedXml(
    generated: GeneratedInvoiceXml,
    check: InvoiceXmlCheck,
): Promise<void> | undefined
export function checkGeneratedXml(
    generated: GeneratedInvoiceXml,
    check: InvoiceXmlCheck,
): Promise<void> | undefined {
    const { sync, validate } = check
    const cache = invoiceProfileCache(generated.invoice, generated.profile)
    const known = cache?.findings?.[generated.syntax]
    if (known !== undefined) return assertNoErrors(known)
    if (sync || validate === undefined) {
        const engine = sync ? xmlInvoiceEngineSync() : readyXmlInvoiceEngine()
        if (engine !== undefined)
            return assertNoErrors(findingsWith(engine, generated))
        if (sync) return undefined
    }
    return sharedFindings(generated, check).then(
        (findings) => findings && assertNoErrors(findings),
    )
}
