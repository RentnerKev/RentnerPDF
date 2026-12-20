// Writes the valid invoices of the validation corpus to
// fixtures/e-invoices/validation/: each sample of the Standards check as
// EN 16931 CII (Factur-X), XRechnung CII and XRechnung UBL, and as
// EN 16931 UBL (the XRechnung UBL with the specification identifier of
// EN 16931). The cases in fixtures/e-invoices/validation/cases/ edit these
// files into invalid invoices. Run with `--check` to compare.
import { readFileSync, writeFileSync } from 'node:fs'
import { invoiceToXml } from '../web/src/index.ts'
import { eInvoiceSamples } from '../web/src/tests/standards/e-invoices.tsx'
import { checkMode } from './unicode-data-generator.ts'

const check = checkMode('generate-invoice-corpus.ts')
const directory = new URL('../fixtures/e-invoices/validation/', import.meta.url)
const xrechnungUbl =
    'urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0'

const stale: string[] = []
for (const { name, invoice } of eInvoiceSamples()) {
    const ubl = invoiceToXml(invoice, { format: 'xrechnung-ubl' })
    const files: Record<string, string> = {
        [`${name}.en16931.cii.xml`]: invoiceToXml(invoice, {
            format: 'factur-x',
        }),
        [`${name}.xrechnung.cii.xml`]: invoiceToXml(invoice, {
            format: 'xrechnung-cii',
        }),
        [`${name}.xrechnung.ubl.xml`]: ubl,
        [`${name}.en16931.ubl.xml`]: ubl.replace(
            `>${xrechnungUbl}<`,
            '>urn:cen.eu:en16931:2017<',
        ),
    }
    for (const [file, text] of Object.entries(files)) {
        const url = new URL(file, directory)
        if (!check) writeFileSync(url, text)
        else if (readFileSync(url, 'utf8').replace(/\r\n/g, '\n') !== text)
            stale.push(file)
    }
}
if (stale.length > 0)
    throw new Error(
        `Out of date: ${stale.join(', ')}; run bun scripts/generate-invoice-corpus.ts`,
    )
