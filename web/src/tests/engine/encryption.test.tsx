// The passwords and permissions of a PDF on both backends, and every function
// that takes them. How the file is encrypted is tested in
// `core/src/encryption/tests.rs`.
import { describe, expect, spyOn, test } from 'bun:test'
import {
    createEngine,
    Document,
    type Engine,
    Note,
    Page,
    type PdfEncryption,
    type PdfPermissions,
    type RenderProgress,
    renderToStream,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import { engineError } from '../../engine/errors.ts'
import { nativeBinding } from '../../native/loader.ts'
import { pageCount, pdfText } from '../fixtures.ts'
import { settle } from '../settle.ts'
import { decrypted, permissionEntry } from './decrypted.ts'

const engines: Engine[] = await Promise.all(
    (['native', 'wasm'] as const).map((backend) => createEngine({ backend })),
)
const [native] = engines as [Engine, Engine]

/** What a file that forbids nothing has as its entry `P`. */
const ALLOWED = -4

const payslip = (
    <Document title="Payslip 4711">
        <Page>
            <Text>Salary</Text>
        </Page>
    </Document>
)
const locked = { userPassword: 'open' } as const satisfies PdfEncryption

/** `text` as the viewer writes a string of a decrypted file. */
function written(text: string): string {
    return `<${Buffer.from(text).toString('hex').toUpperCase()}>`
}

/** Whether `password` opens the payslip, whose title is readable then. */
function opens(pdf: Uint8Array, password: string): boolean {
    const text = decrypted(pdf, password)
    return text?.includes(`/Title ${written('Payslip 4711')}`) ?? false
}

/** Whether `password` opens the PDF that `encryption` protects. */
async function opened(
    encryption: PdfEncryption,
    password: string,
): Promise<boolean> {
    return opens(await native.render(payslip, { encryption }), password)
}

async function permissionsOf(permissions: PdfPermissions): Promise<number> {
    const encryption = { ownerPassword: 'change', permissions }
    return permissionEntry(await native.render(payslip, { encryption }))
}

/** The message of the error for `encryption`. */
async function message(encryption: unknown): Promise<string> {
    const error = await settle(
        native.render(payslip, { encryption: encryption as PdfEncryption }),
    )
    expect(error).toBeInstanceOf(TypeError)
    return (error as Error).message
}

describe.each(engines)('encryption on $backend', (engine) => {
    test('opens with both passwords and no other', async () => {
        const encryption = { userPassword: 'open', ownerPassword: 'change' }
        const pdf = await engine.render(payslip, { encryption })
        expect(pdfText(pdf)).not.toContain('4711')
        for (const password of ['open', 'change'])
            expect(opens(pdf, password)).toBe(true)
        for (const password of ['', 'Open', 'open ', 'changed'])
            expect(decrypted(pdf, password)).toBeUndefined()
        // Every file has keys of its own.
        expect(await engine.render(payslip, { encryption })).not.toEqual(pdf)
    })

    test('works with every function that writes a PDF', async () => {
        const plain = await engine.render(payslip)
        const encryption = locked
        const batch = []
        for await (const result of engine.renderMany([payslip, payslip], {
            encryption,
        }))
            batch.push(result.ok ? result.pdf : result.error)
        const files = [
            engine.renderSync(payslip, { encryption }),
            engine.renderSync(payslip, { encryption, onWarning: () => {} }),
            (await engine.renderDetailed(payslip, { encryption })).pdf,
            await engine.render(payslip, { encryption, onWarning: () => {} }),
            await new Response(
                engine.renderToStream(payslip, { encryption }),
            ).bytes(),
            await new Response(renderToStream(payslip, { encryption })).bytes(),
            await engine.exportPages(plain, { pages: [0], encryption }),
            await engine.mergePdfs([plain, plain], { encryption }),
            ...(batch as Uint8Array[]),
        ]
        expect(files).toHaveLength(10)
        for (const pdf of files) {
            expect(pdf.buffer).toBeInstanceOf(ArrayBuffer)
            expect(decrypted(pdf, '')).toBeUndefined()
            expect(decrypted(pdf, 'open')?.includes('/Type /Page ')).toBe(true)
        }
        expect(await engine.render(payslip)).toEqual(plain)
    })

    test('reports `done` once, after the PDF is encrypted', async () => {
        const updates: RenderProgress[] = []
        const { pageCount: pages } = await engine.renderDetailed(payslip, {
            encryption: locked,
            onProgress: (progress) => updates.push(progress),
        })
        expect(pages).toBe(1)
        expect(updates.filter(({ stage }) => stage === 'done')).toEqual([
            { stage: 'done', page: 1, pages: 1, fraction: 1 },
        ])
    })

    test('keeps the boxes of the layout and hides the text of a note', async () => {
        const document = (
            <Document>
                <Page>
                    <Text>
                        Salary<Note>Ask Jane Doe</Note>
                    </Text>
                </Page>
            </Document>
        )
        const { pdf, warnings } = await engine.renderDetailed(document, {
            encryption: locked,
            debugLayout: true,
        })
        expect(warnings.map(({ code }) => code)).toEqual(['DEBUG_LAYOUT'])
        expect(pdfText(pdf).includes('Jane Doe')).toBe(false)
        const note = `/Contents ${written('Ask Jane Doe')}`
        expect(decrypted(pdf, 'open')?.includes(note)).toBe(true)
    })

    test('refuses PDF/A before the render', async () => {
        const failure = {
            code: 'STANDARD_VIOLATION',
            path: 'standards',
            message: expect.stringContaining('"pdf-a-2b"') as unknown,
        }
        // PDF/A needs a creation date, which the render would report.
        const archive = (
            <Document title="Archive" standard="pdf-a-2b">
                <Page />
            </Document>
        )
        expect(await settle(engine.render(archive))).toMatchObject({
            path: 'meta.creationDate',
        })
        const encryption = locked
        expect(
            await settle(engine.render(archive, { encryption })),
        ).toMatchObject(failure)
        expect(() => engine.renderSync(archive, { encryption })).toThrow(
            '"pdf-a-2b"',
        )
        for await (const result of engine.renderMany([archive], { encryption }))
            expect(result).toMatchObject({ ok: false, error: failure })
        const accessible = (
            <Document title="Accessible" lang="en" standard="pdf-ua-1">
                <Page>
                    <Text>Text</Text>
                </Page>
            </Document>
        )
        const pdf = await engine.render(accessible, { encryption })
        expect(decrypted(pdf, 'open')?.includes('pdfuaid')).toBe(true)
    })

    test('stops with its signal and refuses an engine that was closed', async () => {
        const reason = new Error('the client left')
        const signal = AbortSignal.abort(reason)
        const options = { encryption: locked, signal }
        expect(await settle(engine.render(payslip, options))).toMatchObject({
            code: 'ABORTED',
            cause: reason,
        })
        const closed = await createEngine({ backend: engine.backend })
        await closed.close()
        expect(
            await settle(closed.render(payslip, { encryption: locked })),
        ).toMatchObject({ code: 'ENGINE_CLOSED' })
    })

    test('protects an export of pages that lose their PDF/A claim', async () => {
        const archive = await engine.render(
            <Document
                title="Archive"
                standard="pdf-a-2b"
                creationDate={new Date(0)}
            >
                <Page />
                <Page />
            </Document>,
        )
        const pdf = await engine.exportPages(archive, {
            pages: [1],
            encryption: locked,
        })
        expect(pageCount(pdf)).toBe(1)
        expect(decrypted(pdf, 'open')?.includes('pdfaid')).toBe(false)
    })
})

test('renderSync() reports a failed encryption as an error of the package', () => {
    const { NativeEngine } = nativeBinding()
    const encrypting = spyOn(
        NativeEngine.prototype,
        'encryptPdfSync',
    ).mockImplementation(() => {
        throw engineError('INTERNAL', 'the encryption failed')
    })
    try {
        for (const options of [{}, { onWarning: () => {} }]) {
            let error: unknown
            try {
                native.renderSync(payslip, { ...options, encryption: locked })
            } catch (thrown) {
                error = thrown
            }
            expect(error).toBeInstanceOf(RentnerPdfError)
            expect(error).toMatchObject({
                code: 'INTERNAL',
                message: 'the encryption failed',
            })
        }
        expect(encrypting).toHaveBeenCalledTimes(2)
    } finally {
        encrypting.mockRestore()
    }
})

describe('passwords', () => {
    test('are the same however the keyboard writes them', async () => {
        // Composed and decomposed, a wide letter, a ligature, a non-breaking
        // space, and a soft hyphen that nobody sees.
        for (const [typed, hashed] of [
            ['gr\u00fcn', 'gr\u00fcn'],
            ['gru\u0308n', 'gr\u00fcn'],
            ['\uff21bc', 'Abc'],
            ['\ufb01n', 'fin'],
            ['a\u00a0b', 'a b'],
            ['I\u00adX', 'IX'],
            ['\u05d0\u05d1', '\u05d0\u05d1'],
            ['\u05d01-\u20ac\u05d1', '\u05d01-\u20ac\u05d1'],
            ['密码🔑', '密码🔑'],
        ] as const) {
            // eslint-disable-next-line no-await-in-loop -- one after the other
            const isOpen = await opened({ userPassword: typed }, hashed)
            expect([typed, isOpen]).toEqual([typed, true])
        }
    })

    test('open with all permissions without an owner password', async () => {
        const pdf = await native.render(payslip, { encryption: locked })
        expect(permissionEntry(pdf)).toBe(ALLOWED)
    })

    test('refuse what no reader could enter, without showing it', async () => {
        for (const [userPassword, reason] of [
            ['', 'must not be empty'],
            ['\u00ad', 'must not be empty'],
            [4711, 'must be a string'],
            ['secret\n', 'contains a character that a password cannot have'],
            ['secret\u{e000}', 'contains a character'],
            ['secret\u05d0', 'right-to-left'],
            ['\u05d01', 'right-to-left'],
            // A vowel sign and a digit of Devanagari, which are no letters.
            ['\u05d0\u093e\u05d0', 'right-to-left'],
            ['\u05d0\u0967\u05d0', 'right-to-left'],
            ['secret'.repeat(22), 'at most 127 bytes'],
            ['ü'.repeat(64), 'at most 127 bytes'],
        ] as const) {
            // eslint-disable-next-line no-await-in-loop -- one after the other
            const text = await message({ userPassword })
            expect(text).toStartWith('encryption.userPassword ')
            expect(text).toContain(reason)
            expect(text).not.toContain('secret')
        }
        expect(await message({ ownerPassword: '' })).toBe(
            'encryption.ownerPassword must not be empty',
        )
        const longest = 'ü'.repeat(63) + 'u'
        expect(await opened({ userPassword: longest }, longest)).toBe(true)
    })
})

describe('permissions', () => {
    // Bits of ISO 32000-2, table 22; bit 1 is the lowest.
    const print = 1 << 2
    const modify = 1 << 3
    const copy = 1 << 4
    const annotate = 1 << 5
    const fillForms = 1 << 8
    const assemble = 1 << 10
    const highQuality = 1 << 11

    test.each<[PdfPermissions, number]>([
        [{ print: false }, print | highQuality],
        [{ print: 'low-resolution' }, highQuality],
        [{ print: true, copy: false }, copy],
        [{ modify: false }, modify | assemble],
        [{ modify: false, assemble: true }, modify],
        [{ annotate: false }, annotate | fillForms],
        [{ annotate: false, fillForms: true }, annotate],
        [
            { print: false, copy: false, modify: false, annotate: false },
            print |
                highQuality |
                copy |
                modify |
                assemble |
                annotate |
                fillForms,
        ],
    ])('%j', async (permissions, denied) => {
        expect(await permissionsOf(permissions)).toBe(ALLOWED - denied)
    })

    test('leave a file that opens without a password', async () => {
        const encryption = { ownerPassword: 'x', permissions: { copy: false } }
        expect(await opened(encryption, '')).toBe(true)
        expect(await opened(encryption, 'x')).toBe(true)
        expect(await opened(encryption, 'y')).toBe(false)
    })

    test('explain what would have no effect', async () => {
        const deny = { copy: false }
        for (const [encryption, reason] of [
            [{}, 'protects nothing'],
            [{ ownerPassword: 'x' }, 'protects nothing'],
            [{ ownerPassword: 'x', permissions: {} }, 'protects nothing'],
            [{ userPassword: 'x', permissions: deny }, 'needs an owner'],
            [
                {
                    userPassword: '\uff21',
                    ownerPassword: 'A',
                    permissions: deny,
                },
                'differs from the userPassword',
            ],
            [
                { ownerPassword: 'x', permissions: { fillForms: false } },
                'fillForms: false needs annotate: false',
            ],
            [
                { ownerPassword: 'x', permissions: { assemble: false } },
                'assemble: false needs modify: false',
            ],
            [
                { ownerPassword: 'x', permissions: { copying: false } },
                'encryption.permissions has no option "copying"; it takes print, copy, modify, annotate, fillForms, assemble',
            ],
            [
                { ownerPassword: 'x', permissions: { print: 'no' } },
                "encryption.permissions.print must be true or false or 'low-resolution'",
            ],
            [
                { ownerPassword: 'x', permissions: { copy: 0 } },
                'encryption.permissions.copy must be true or false',
            ],
            [{ ownerPassword: 'x', permissions: null }, 'must be an object'],
            [{ password: 'x' }, 'encryption has no option "password"'],
            ['x', 'encryption must be an object'],
            [null, 'encryption must be an object'],
        ] as const) {
            // eslint-disable-next-line no-await-in-loop -- one after the other
            expect(await message(encryption)).toContain(reason)
        }
    })
})
