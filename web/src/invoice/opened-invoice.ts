import { throwIfAborted } from '../engine/abort.ts'
import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import { isPdfHead, isXmlHead } from '../engine/xml-head.ts'
import { readXmlInvoice } from './read-xml-invoice.ts'
import { receivedInvoice } from './received-invoice.ts'
import type { InvoicePlatform } from './Types/invoice-platform.types.ts'
import type {
    InvoiceProblem,
    InvoiceProblemCode,
    InvoiceSource,
    OpenedInvoice,
    OpenInvoiceOptions,
    ReceivedInvoiceValidation,
} from './Types/open-invoice.types.ts'
import type { XmlInvoiceValidation } from './Types/xml-invoice-validation.types.ts'
import type {
    XmlInvoice,
    XmlInvoiceReading,
    XmlInvoiceReadOptions,
} from './Types/xml-invoice.types.ts'
import { validateXmlInvoice } from './validate-xml-invoice.ts'
import { createXmlInvoiceReport } from './xml-invoice-report.ts'

const unsupportedMessage =
    'The XML is no invoice in the format of EN 16931 (CII or UBL 2.1)'

/** The XML of an invoice, which nobody else can change, and its name. */
interface InvoiceXml {
    readonly xml: string | Uint8Array<ArrayBuffer>
    readonly fileName: string | undefined
}

async function contentOf(source: InvoiceSource): Promise<string | Uint8Array> {
    if (typeof source === 'string' || source instanceof Uint8Array)
        return source
    if (source instanceof ArrayBuffer) return new Uint8Array(source)
    if (typeof source?.arrayBuffer === 'function')
        return new Uint8Array(await source.arrayBuffer())
    throw new TypeError(
        'openInvoice() takes a PDF or an XML file: a File, a Blob, its bytes or, for XML, a string',
    )
}

/** `slice()` of a Node.js `Buffer` would share its memory. */
function ownCopy(xml: string | Uint8Array): string | Uint8Array<ArrayBuffer> {
    return typeof xml === 'string' ? xml : new Uint8Array(xml)
}

function nameOf(source: InvoiceSource): string | undefined {
    const name: unknown =
        typeof source === 'object' && 'name' in source ? source.name : undefined
    return typeof name === 'string' && name !== '' ? name : undefined
}

function problem(code: InvoiceProblemCode, message: string): InvoiceProblem {
    return { code, message }
}

function sentence(message: string): string {
    return message.charAt(0).toUpperCase() + message.slice(1)
}

/** What `error` says about the PDF, or undefined if it is not to blame. */
function pdfProblem(error: unknown): InvoiceProblem | undefined {
    if (!(error instanceof RentnerPdfError)) return undefined
    if (error.code === 'LIMIT_EXCEEDED')
        return problem('LIMIT_EXCEEDED', sentence(error.message))
    if (error.code !== 'UNSUPPORTED_PDF') return undefined
    return error.details?.reason === 'encrypted'
        ? problem(
              'ENCRYPTED',
              'The PDF is protected with a password or restricted permissions, so its invoice cannot be read',
          )
        : problem('UNREADABLE', sentence(error.message))
}

/** What the reader says about XML that it refuses. */
function xmlProblem(
    reading: Exclude<XmlInvoiceReading, { readonly status: 'ready' }>,
    looksLikeXml: boolean,
): InvoiceProblem {
    if (reading.status === 'unsupported')
        return problem('UNSUPPORTED', unsupportedMessage)
    const { reason, message, line, column } = reading
    if (reason === 'limit') return problem('LIMIT_EXCEEDED', message)
    if (!looksLikeXml)
        return problem(
            'NO_INVOICE',
            'The file is neither a PDF nor the XML of an invoice',
        )
    const position =
        line === undefined
            ? ''
            : ` (line ${line}${column === undefined ? '' : `, column ${column}`})`
    return problem(
        'UNREADABLE',
        `The XML of the invoice cannot be read: ${message}${position}`,
    )
}

/** Splits the findings of a validation. */
function validationResult(
    validation: XmlInvoiceValidation,
): ReceivedInvoiceValidation {
    if ('findings' in validation) {
        const { findings, unchecked, status } = validation
        return {
            valid: status === 'valid',
            errors: findings.filter(({ severity }) => severity === 'error'),
            warnings: findings.filter(({ severity }) => severity === 'warning'),
            unchecked,
            message: undefined,
        }
    }
    return {
        valid: false,
        errors: [],
        warnings: [],
        unchecked: [],
        message:
            'message' in validation ? validation.message : unsupportedMessage,
    }
}

/** The XML in a PDF, or why there is none. */
async function xmlOfPdf(
    { getInvoiceFile }: InvoicePlatform,
    pdf: string | Uint8Array,
    signal: AbortSignal | undefined,
): Promise<InvoiceXml | InvoiceProblem> {
    if (typeof pdf === 'string')
        return problem(
            'UNREADABLE',
            'The PDF was read as text, which damages it: open the file or its bytes',
        )
    try {
        const file = await getInvoiceFile(pdf, signal ? { signal } : {})
        return file === undefined
            ? problem('NO_INVOICE', 'The PDF contains no electronic invoice')
            : { xml: arrayBufferBytes(file.xml), fileName: file.name }
    } catch (error) {
        const found = pdfProblem(error)
        if (found === undefined) throw error
        return found
    }
}

function startsLikeXml(xml: string | Uint8Array): boolean {
    return typeof xml === 'string' ? /^\s*</.test(xml) : isXmlHead(xml)
}

/** The functions of an opened invoice, all on the XML that was read. */
function opened(
    platform: InvoicePlatform,
    { xml, fileName }: InvoiceXml,
    xmlInvoice: XmlInvoice,
    reader: XmlInvoiceReadOptions,
): OpenedInvoice {
    let validating: Promise<XmlInvoiceValidation> | undefined
    /** Validates once for all calls, and again after a failure. */
    function validation(): Promise<XmlInvoiceValidation> {
        validating ??= validateXmlInvoice(xml, reader).catch(
            (error: unknown) => {
                validating = undefined
                throw error
            },
        )
        return validating
    }
    return {
        invoice: receivedInvoice(xmlInvoice),
        xmlInvoice,
        // A copy, so that a change of it does not reach the functions.
        xml: ownCopy(xml),
        fileName,
        validate: async () => validationResult(await validation()),
        toReport: async () =>
            createXmlInvoiceReport(
                await validation(),
                xml,
                fileName === undefined ? {} : { fileName },
            ),
        async toPdf(rendering = {}) {
            const { receivedInvoicePdf } =
                await import('./received-invoice-pdf.ts')
            return receivedInvoicePdf(
                platform,
                xml,
                xmlInvoice,
                fileName ?? 'invoice.xml',
                rendering,
            )
        },
    }
}

/** `openInvoice()` with the engines of a server, a Worker or a page. */
export async function openInvoiceWith(
    platform: InvoicePlatform,
    source: InvoiceSource,
    options: OpenInvoiceOptions = {},
): Promise<OpenedInvoice | InvoiceProblem> {
    const { signal, limits } = options
    throwIfAborted(signal)
    const content = await contentOf(source)
    throwIfAborted(signal)
    const isPdf = isPdfHead(content)
    const file: InvoiceXml | InvoiceProblem = isPdf
        ? await xmlOfPdf(platform, content, signal)
        : {
              xml: ownCopy(content),
              fileName: options.fileName ?? nameOf(source),
          }
    if ('code' in file) return file
    const reader: XmlInvoiceReadOptions = {
        ...(limits && { limits }),
        assetBaseUrl: options.assetBaseUrl ?? platform.assetBaseUrl?.(),
    }
    const reading = await readXmlInvoice(file.xml, reader)
    throwIfAborted(signal)
    return reading.status === 'ready'
        ? opened(platform, file, reading.invoice, reader)
        : xmlProblem(reading, isPdf || startsLikeXml(file.xml))
}
