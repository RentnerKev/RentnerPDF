import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { type Engine, invoiceToXml } from '../../web/src/index.ts'
import { eInvoiceSamples } from '../../web/src/tests/standards/e-invoices.tsx'
import {
    validateFacturX,
    validateXRechnungen,
    type XRechnungSample,
} from './validators.ts'

interface EInvoiceChecks {
    readonly engine: Engine
    readonly java: string
    readonly mustangJar: string
    readonly kositJar: string
    readonly configuration: string
    readonly out: string
}

export async function validateEInvoices({
    engine,
    java,
    mustangJar,
    kositJar,
    configuration,
    out,
}: EInvoiceChecks): Promise<boolean> {
    mkdirSync(out, { recursive: true })
    const samples = await Promise.all(
        eInvoiceSamples().map(async ({ name, invoice, document, complete }) => {
            const pdfs = [`${name}-factur-x`, `${name}-complete`]
            const cii = join(out, `${name}-xrechnung-cii.xml`)
            const ubl = join(out, `${name}-xrechnung-ubl.xml`)

            writeFileSync(
                cii,
                invoiceToXml(invoice, { format: 'xrechnung-cii' }),
            )
            writeFileSync(
                ubl,
                invoiceToXml(invoice, { format: 'xrechnung-ubl' }),
            )
            const files = await Promise.all(
                [document, complete].map((page) => engine.render(page)),
            )
            for (const [index, pdf] of pdfs.entries())
                writeFileSync(join(out, `${pdf}.pdf`), files[index]!)

            const xml: XRechnungSample[] = [
                { file: cii, scenario: 'CII' },
                {
                    file: ubl,
                    scenario:
                        invoice.type === 'credit-note'
                            ? 'UBL CreditNote'
                            : 'UBL Invoice',
                },
            ]
            return { pdfs, xml }
        }),
    )
    const pdfResults = samples
        .flatMap(({ pdfs }) => pdfs)
        .map((pdf) =>
            validateFacturX(
                java,
                mustangJar,
                join(out, `${pdf}.pdf`),
                join(out, `${pdf}-mustang.xml`),
            ),
        )
    const xrechnungPassed = validateXRechnungen(
        java,
        kositJar,
        configuration,
        out,
        samples.flatMap(({ xml }) => xml),
    )
    return pdfResults.every(Boolean) && xrechnungPassed
}
