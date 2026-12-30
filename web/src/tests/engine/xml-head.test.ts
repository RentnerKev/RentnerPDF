import { expect, test } from 'bun:test'
import { isPdfHead, isXmlHead } from '../../engine/xml-head.ts'
import { fixture } from '../fixtures.ts'

function latin1(text: string) {
    return Uint8Array.from(text, (c) => c.charCodeAt(0))
}
function utf16(text: string, bigEndian: boolean, mark: boolean) {
    const bytes = new Uint8Array((text.length + (mark ? 1 : 0)) * 2)
    const view = new DataView(bytes.buffer)
    const units = mark ? `\uFEFF${text}` : text
    for (let at = 0; at < units.length; at++)
        view.setUint16(at * 2, units.charCodeAt(at), !bigEndian)
    return bytes
}

test('recognizes invoice XML in the encodings that the reader decodes', () => {
    for (const name of [
        'zugferd/factur-x.xml',
        'e-invoices/all-fields-credit-note.cii.xml',
        'e-invoices/all-fields-credit-note.ubl.xml',
    ])
        expect(isXmlHead(new Uint8Array(fixture(name)))).toBe(true)
    const declared = '<?xml version="1.0"?><Invoice/>'
    for (const head of [
        latin1(declared),
        latin1(`\xEF\xBB\xBF${declared}`),
        latin1(
            '\r\n\t <!-- exported --><rsm:CrossIndustryInvoice xmlns:rsm="urn:x"/>',
        ),
        latin1('<?xml version="1.0" encoding="ISO-8859-1"?><Invoice>\xE4'),
        utf16(declared, true, true),
        utf16(declared, false, true),
        utf16(declared, true, false),
        utf16(declared, false, false),
        // Damaged XML is still XML, so that the viewer can say so.
        latin1('<Invoice xmlns="urn:x"><ID>1</Invoice>'),
        latin1('<?xml version="1.0"?><!DOCTYPE Invoice><Invoice/>'),
    ])
        expect(isXmlHead(head)).toBe(true)
})

test('leaves PDFs and other files to the PDF reader', () => {
    for (const name of ['pdf/letterhead.pdf', 'pdf/viewer-form.pdf'])
        expect(isXmlHead(new Uint8Array(fixture(name)))).toBe(false)
    for (const head of [
        latin1('%PDF-1.7\n%\xE2\xE3\xCF\xD3'),
        // PDF readers find the header after other bytes.
        latin1(`${' '.repeat(100)}%PDF-1.4`),
        latin1(`<garbage/>\n%PDF-1.4`),
        latin1(''),
        latin1('This is a letter, not a PDF.'),
        latin1('\x00\x01\x02\x03'),
        latin1('\xA0<?xml version="1.0"?><Invoice/>'),
        // Markup that says nothing of XML, such as a fragment of HTML.
        latin1('<p>Not a PDF</p>'),
        latin1('<Invoice><ID>1</ID></Invoice>'),
        // The error page of a server is no invoice to read.
        latin1('<!DOCTYPE html><html><body>Not found</body></html>'),
        latin1('\n<!doctype HTML>'),
        latin1('<html lang="en">'),
        latin1('<HTML>'),
        utf16('<html>', false, true),
    ])
        expect(isXmlHead(head)).toBe(false)
    // XHTML and other XML are XML, which the invoice reader refuses.
    expect(isXmlHead(latin1('<htmlish xmlns="urn:x"/>'))).toBe(true)
    expect(isXmlHead(latin1('<?xml version="1.0"?><html/>'))).toBe(true)
})

test('decides on the first KiB', () => {
    const xml = latin1(
        `<?xml version="1.0"?><Invoice>${'x'.repeat(2000)}%PDF-1.4</Invoice>`,
    )
    expect(isXmlHead(xml)).toBe(true)
    expect(
        isXmlHead(latin1(`${' '.repeat(1100)}<?xml version="1.0"?><Invoice/>`)),
    ).toBe(false)
    expect(
        isXmlHead(
            latin1(`<Invoice>${' '.repeat(1100)}xmlns="urn:x"</Invoice>`),
        ),
    ).toBe(false)
})

test('isPdfHead() finds the header within the first KiB, also in a text', () => {
    for (const file of ['%PDF-1.7\n', `${'\0'.repeat(1019)}%PDF-1.7`])
        for (const form of [file, latin1(file)])
            expect(isPdfHead(form)).toBe(true)
    for (const file of ['', '<x/>', 'PDF-1.7', `${' '.repeat(1020)}%PDF-1.7`])
        for (const form of [file, latin1(file)])
            expect(isPdfHead(form)).toBe(false)
})

test('declared XML that names a PDF header is no PDF', () => {
    const xml = '<?xml version="1.0"?><!-- from a %PDF-1.7 file --><Invoice/>'
    for (const form of [xml, `\uFEFF${xml}`, latin1(xml)])
        expect(isPdfHead(form)).toBe(false)
    expect(isXmlHead(latin1(xml))).toBe(true)
})
