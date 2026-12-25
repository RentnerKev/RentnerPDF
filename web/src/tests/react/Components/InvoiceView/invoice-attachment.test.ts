import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    attachmentBytes,
    savedFile,
} from '../../../../react/Components/InvoiceView/invoice-attachment.ts'

const pdf = 'application/pdf'
const binary = 'application/octet-stream'

function saved(name: string | undefined, mimeType?: string) {
    return savedFile({ content: '', name, mimeType }, 'attachment')
}
function nameOf(name: string | undefined, mimeType = pdf) {
    return saved(name, mimeType).name
}

/** The bytes that a name takes in a file system. */
function size(name: string) {
    return new TextEncoder().encode(name).length
}

test('uses the types that the validation allows, and no others', () => {
    const lists = readFileSync(
        new URL(
            '../../../../../../core/src/invoice/validate/codes/lists.rs',
            import.meta.url,
        ),
        'utf8',
    )
    const allowed = /static MIME: &str = "([^"]+)"/.exec(lists)![1]!.split(' ')
    expect(allowed).toContain(pdf)
    expect(allowed.map((type) => saved('file', type))).toEqual(
        allowed.map((type) => ({
            name: expect.stringMatching(/^file\.[a-z]{3,4}$/),
            type,
        })),
    )
    // Types ignore case.
    expect(saved('photo.JPEG', 'Image/JPEG')).toEqual({
        name: 'photo.JPEG',
        type: 'image/jpeg',
    })
    for (const type of [
        undefined,
        '',
        'text/html',
        'image/svg+xml',
        'application/xml',
        'application/pdf; charset=utf-8',
        // No key of an object.
        'constructor',
        '__proto__',
    ])
        expect(saved('page.html', type)).toEqual({
            name: 'page.html',
            type: binary,
        })
})

test('names a file by its type where its name does not', () => {
    expect(nameOf('timesheet.pdf')).toBe('timesheet.pdf')
    expect(nameOf('Timesheet.PDF')).toBe('Timesheet.PDF')
    expect(nameOf('timesheet')).toBe('timesheet.pdf')
    expect(nameOf('Lieferschein 2026.11')).toBe('Lieferschein 2026.11.pdf')
    // What the type hides shows in the name.
    expect(nameOf('setup.exe')).toBe('setup.exe.pdf')
    expect(nameOf('timesheet.pdf.exe', binary)).toBe('timesheet.pdf.exe')
    expect(nameOf('photo.jpeg', 'image/jpeg')).toBe('photo.jpeg')
    expect(nameOf('photo', 'image/jpeg')).toBe('photo.jpg')
})

test('keeps a name to a single path component', () => {
    expect(nameOf('../../.ssh/config', binary)).toBe('_.._.ssh_config')
    expect(nameOf('C:\\Temp\\a.pdf')).toBe('C__Temp_a.pdf')
    expect(nameOf('a.pdf:stream', binary)).toBe('a.pdf_stream')
    expect(nameOf('a<b>|"c"?*.pdf')).toBe('a_b___c___.pdf')
    expect(nameOf('.htaccess', binary)).toBe('htaccess')
    for (const name of [undefined, '', ' ', '.', '..', ' . . ', '\u202e']) {
        expect(nameOf(name)).toBe('attachment.pdf')
        expect(nameOf(name, binary)).toBe('attachment')
        const file = { content: '', name, mimeType: pdf }
        expect(savedFile(file, 'Anhang').name).toBe('Anhang.pdf')
    }
})

test('drops what makes a name read otherwise', () => {
    // Shown as "invoiceexe.pdf" with the right-to-left override.
    expect(nameOf('invoice\u202efdp.exe', binary)).toBe('invoicefdp.exe')
    expect(nameOf('a\u061c\u200e\u200f\u2066\u2069b.pdf')).toBe('ab.pdf')
    expect(nameOf(`a.pdf${'\u00a0 \u3000'.repeat(40)}.exe`, binary)).toBe(
        'a.pdf.exe',
    )
    expect(nameOf('a\tb\r\nc\u2028d.pdf')).toBe('a b c d.pdf')
    expect(nameOf('a\u0000b\u0085c.pdf')).toBe('a_b_c.pdf')
    // Letters of every script and joined characters stay.
    expect(nameOf('Müller – 請求書 👩‍💻.pdf')).toBe('Müller – 請求書 👩‍💻.pdf')
    expect(nameOf('חשבונית.pdf')).toBe('חשבונית.pdf')
})

test('avoids the names that Windows reserves or changes', () => {
    for (const name of ['CON', 'nul.pdf', 'Com1', 'LPT¹.pdf', 'aux .pdf'])
        expect(nameOf(name)).toStartWith('_')
    expect(nameOf('nul.tar.gz', binary)).toBe('_nul.tar.gz')
    expect(nameOf('CONIN$', binary)).toBe('_CONIN$')
    for (const name of ['CONTRACT.pdf', 'com10.pdf', 'null.pdf', 'Prn1.pdf'])
        expect(nameOf(name)).toBe(name)
    expect(nameOf('setup.exe. . ', binary)).toBe('setup.exe')
})

test('shortens a long name before its extension', () => {
    expect(nameOf(`${'a'.repeat(300)}.pdf`)).toBe(`${'a'.repeat(196)}.pdf`)
    expect(nameOf('a'.repeat(300), binary)).toBe('a'.repeat(200))
    // Three and four bytes a character, which stay whole.
    for (const character of ['請', '👩']) {
        const name = nameOf(`${character.repeat(300)}.pdf`)
        expect(size(name)).toBeWithin(195, 201)
        expect(name).toBe(
            `${character.repeat(Math.floor(196 / size(character)))}.pdf`,
        )
    }
    expect(nameOf(`${'a'.repeat(195)} b.pdf`)).toBe(`${'a'.repeat(195)}.pdf`)
    // A tail that is no extension does not take the place of the name.
    expect(size(nameOf(`a.${'請'.repeat(300)}`, binary))).toBeWithin(195, 201)
})

test('cleans a hostile name in linear time', () => {
    const started = performance.now()
    for (const part of ['.', ' ', '. ', 'a.', '\u202e'])
        nameOf(`a${part.repeat(500_000)}b`, binary)
    expect(performance.now() - started).toBeLessThan(5_000)
})

test('decodes Base64 with white space anywhere', () => {
    const bytes = Uint8Array.from({ length: 1000 }, (_, index) => index)
    const text = Buffer.from(bytes).toString('base64')
    expect(attachmentBytes(text)).toEqual(bytes)
    const lines = text.replace(/.{76}/g, '$&\r\n    ')
    expect(attachmentBytes(`\n\t${lines}\n`)).toEqual(bytes)
    expect(attachmentBytes('Q Q = =')).toEqual(new Uint8Array([65]))
})

test('refuses text that is no Base64', () => {
    for (const text of [
        'not Base64!',
        // The end is missing, or the padding stands elsewhere.
        'JVBERi0xLj',
        'QQ',
        'QQ=',
        'Q===',
        '====',
        'QQ==QUJD',
        // The alphabet for URLs, and white space that XML does not know.
        'QUI-',
        'QUI_',
        'QUJD\u00a0\u00a0\u00a0\u00a0',
    ])
        expect(attachmentBytes(text)).toBeUndefined()
})
