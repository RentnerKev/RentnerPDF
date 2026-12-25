import { pathToFileURL } from 'node:url'
import { extractAttachments, type getDocumentProxy } from 'unpdf'
import type { XmlInvoiceValidation } from '../../../web/src/invoice/Types/xml-invoice-validation.types.ts'
import type { GateCheck } from '../measure/Types/result.types.ts'
import type { InvoiceScenario } from '../scenarios/Types/scenario.types.ts'
import { localBuild, missingBuildMessage } from './local-build.ts'
import { isRecord } from './record.ts'

// The correctness gate of an S8 e-invoice: the Factur-X XML attached to the
// PDF, and its validation with the full rules of the measured build.

type ValidateXmlInvoice = (xml: string) => Promise<XmlInvoiceValidation>

/**
 * `validateXmlInvoice()` of the measured build, or `undefined` for builds
 * before v1.3.2, which do not export it.
 */
const loadValidation = async (): Promise<ValidateXmlInvoice | undefined> => {
    const build = localBuild()
    if (build === undefined) throw new Error(missingBuildMessage)
    // The documented development override, as in the RentnerPDF adapter.
    process.env.RENTNERPDF_NATIVE_LIBRARY_PATH ??= build.native
    const pdf: unknown = await import(pathToFileURL(build.entry).href)
    return isRecord(pdf) && typeof pdf.validateXmlInvoice === 'function'
        ? (pdf.validateXmlInvoice as ValidateXmlInvoice)
        : undefined
}

const validationCheck = async (xml: string): Promise<GateCheck> => {
    const name = 'e-invoice validation'
    const validate = await loadValidation()
    if (validate === undefined) {
        return {
            name,
            status: 'skipped',
            required: false,
            detail: 'this build has no validateXmlInvoice(); it checked the basic rules of the invoice when it rendered',
        }
    }
    const validation = await validate(xml)
    const findings = 'findings' in validation ? validation.findings : []
    const errors = findings.filter(({ severity }) => severity === 'error')
    const passed = validation.status === 'valid' && errors.length === 0
    return {
        name,
        status: passed ? 'passed' : 'failed',
        required: true,
        detail: passed
            ? `validateXmlInvoice(): valid, ${findings.length} warning(s)`
            : `validateXmlInvoice(): ${validation.status}${errors
                  .slice(0, 3)
                  .map(({ rule, message }) => `; ${rule}: ${message}`)
                  .join('')}`,
    }
}

/**
 * The checks of an e-invoice: a `factur-x.xml` attachment that names the
 * invoice, and `validateXmlInvoice()` without errors (skipped for builds
 * without it).
 */
export const eInvoiceChecks = async (
    pdf: Awaited<ReturnType<typeof getDocumentProxy>>,
    scenario: InvoiceScenario,
): Promise<GateCheck[]> => {
    const attachment = (await extractAttachments(pdf)).find(
        ({ filename }) => filename === 'factur-x.xml',
    )
    const xml =
        attachment === undefined
            ? undefined
            : new TextDecoder().decode(attachment.data)
    const number = scenario.invoice.number
    const attached: GateCheck = {
        name: 'e-invoice XML',
        status: xml?.includes(`>${number}<`) === true ? 'passed' : 'failed',
        required: true,
        detail:
            xml === undefined
                ? 'no factur-x.xml attachment'
                : `factur-x.xml, ${xml.length} characters, invoice ${number}`,
    }
    if (xml === undefined) return [attached]
    return [attached, await validationCheck(xml)]
}
