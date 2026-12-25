import { beforeAll, describe, expect, test } from 'bun:test'
import { PDF } from '@libpdf/core'
import { ContentInfo, SignedData } from 'pkijs'
import { createEngine } from '@rentnerkev/pdf'
import { signGeneratedPdf } from '@rentnerkev/pdf/signing'
import manifest from '../../../package.json' with { type: 'json' }
import { equalBytes } from '../engine/bytes.ts'
import { checkRevision } from '../signing/revision.ts'
import { externalSigner, identity, timestamp } from './signing-credentials.ts'

type Identity = Awaited<ReturnType<typeof identity>>
let root: Identity, leaf: Identity, tsa: Identity
let signer: Awaited<ReturnType<typeof externalSigner>>
let source: Uint8Array, archival: Uint8Array, accessible: Uint8Array
const timestampEku = '1.3.6.1.5.5.7.3.8'
function stamp(
    anchors: Uint8Array[],
    time: (value: Uint8Array) => Promise<Uint8Array>,
) {
    return signGeneratedPdf(source, {
        level: 'B-T',
        signer,
        tsa: { trustedCertificates: anchors, timestamp: time },
    })
}

beforeAll(async () => {
    root = await identity(1)
    leaf = await identity(2, root.cert, root.key)
    tsa = await identity(3, root.cert, root.key, [timestampEku])
    signer = await externalSigner(leaf)
    const engine = await createEngine()
    try {
        const pages = [
            { children: [{ t: 'text' as const, text: 'Signature fixture' }] },
        ]
        source = await engine.render({ pages })
        archival = await engine.render({
            meta: { title: 'Archive', creationDate: '2026-01-01T10:00:00Z' },
            standards: ['pdf-a-2u'],
            pages,
        })
        accessible = await engine.render({
            meta: { title: 'Accessible', lang: 'en' },
            standards: ['pdf-ua-1'],
            pages,
        })
    } finally {
        await engine.close()
    }
})

test('compares bytes across word boundaries and unaligned views', () => {
    for (const length of [0, 1, 3, 4, 5, 65]) {
        const left = new Uint8Array(length + 4).subarray(4)
        left.fill(23)
        for (const offset of [0, 1, 2, 3, 4]) {
            const right = new Uint8Array(length + offset).subarray(offset)
            right.set(left)
            expect(equalBytes(left, right)).toBe(true)
            if (length === 0) continue
            right[length - 1] = 24
            expect(equalBytes(left, right)).toBe(false)
            expect(equalBytes(left, right.subarray(1))).toBe(false)
        }
    }
})

describe('optional PAdES signing', () => {
    test('keeps signing packages optional', () => {
        expect(manifest).not.toHaveProperty('dependencies')
        expect(manifest.exports['./signing']).toEqual({
            types: './dist/signing.d.ts',
            import: './dist/signing.js',
        })
        for (const name of ['@libpdf/core', 'pkijs'] as const) {
            expect(manifest.peerDependenciesMeta[name].optional).toBe(true)
            expect(manifest.peerDependencies[name]).toBe(
                manifest.devDependencies[name],
            )
        }
    })
    for (const level of ['B-B', 'B-T'] as const)
        test(
            level + ' signs the full file in a single incremental revision',
            async () => {
                const pdf = await signGeneratedPdf(source, {
                    level,
                    signer,
                    tsa: {
                        trustedCertificates: [root.certificate],
                        timestamp: (digest) => timestamp(digest, tsa),
                    },
                })
                expect(pdf.subarray(0, source.length)).toEqual(source)
                const parsed = await PDF.load(pdf)
                const fields = parsed.getForm()?.getSignatureFields()
                expect(fields).toHaveLength(1)
                const value = fields![0]!.getSignatureDict()!
                expect(value.getName('SubFilter')?.value).toBe(
                    'ETSI.CAdES.detached',
                )
                const range = value.getArray('ByteRange')!
                const numbers = [0, 1, 2, 3].map((i) => {
                    const part = range.at(i)
                    if (part?.type !== 'number')
                        throw new Error('Expected numeric ByteRange')
                    return part.value
                })
                const [start, before, after, tail] = numbers as [
                    number,
                    number,
                    number,
                    number,
                ]
                expect(start).toBe(0)
                expect(before).toBeGreaterThan(source.length)
                expect(after + tail).toBe(pdf.length)
                expect(pdf[before]).toBe(60)
                expect(pdf[after - 1]).toBe(62)
                const contents = value.getString('Contents')!.bytes
                expect(
                    Buffer.from(pdf.subarray(before + 1, after - 1))
                        .toString()
                        .toLowerCase(),
                ).toBe(Buffer.from(contents).toString('hex'))
                const signedBytes = new Uint8Array([
                    ...pdf.subarray(0, before),
                    ...pdf.subarray(after),
                ])
                const cms = new SignedData({
                    schema: ContentInfo.fromBER(contents).content,
                })
                expect(
                    await cms.verify({ signer: 0, data: signedBytes.buffer }),
                ).toBe(true)
                expect(
                    cms.signerInfos[0]?.signedAttrs?.attributes.map(
                        (entry) => entry.type,
                    ),
                ).toContain('1.2.840.113549.1.9.16.2.47')
                expect(
                    cms.signerInfos[0]?.unsignedAttrs?.attributes.some(
                        (entry) => entry.type === '1.2.840.113549.1.9.16.2.14',
                    ) ?? false,
                ).toBe(level === 'B-T')
                if (level === 'B-B') {
                    const expected = new Uint8Array(
                        cms.signerInfos[0]!.signature.getValue(),
                    )
                    const lowerCase = new Uint8Array(pdf)
                    for (
                        let offset = before + 1;
                        offset < after - 1;
                        offset += 1
                    ) {
                        const byte = lowerCase[offset] ?? 0
                        if (byte >= 65 && byte <= 70)
                            lowerCase[offset] = byte | 32
                    }
                    await checkRevision(source, lowerCase, expected)
                    lowerCase[after - 2] = 88
                    await expect(
                        checkRevision(source, lowerCase, expected),
                    ).rejects.toThrow(/ByteRange/)
                }
                signedBytes[15]! ^= 1
                await expect(
                    cms.verify({ signer: 0, data: signedBytes.buffer }),
                ).rejects.toThrow()
                await expect(
                    signGeneratedPdf(pdf, {
                        level,
                        signer,
                        tsa: {
                            trustedCertificates: [root.certificate],
                            timestamp: (digest) => timestamp(digest, tsa),
                        },
                    }),
                ).rejects.toThrow(/fresh PDF/)
            },
        )
    test('snapshots input bytes, certificates and callbacks before invoking external code', async () => {
        const buffer = new Uint8Array(source)
        const copy = {
            ...signer,
            certificate: new Uint8Array(signer.certificate),
        }
        const pending = signGeneratedPdf(buffer, { level: 'B-B', signer: copy })
        buffer.fill(0)
        copy.certificate.fill(0)
        copy.signDigest = () => Promise.reject(new Error('replaced callback'))
        const signed = await pending
        expect(signed.subarray(0, source.length)).toEqual(source)
    })
    test('rejects a signature from a different key and RSA keys smaller than 2048 bits', async () => {
        const other = await externalSigner(tsa)
        await expect(
            signGeneratedPdf(source, {
                level: 'B-B',
                signer: {
                    ...signer,
                    signDigest: (digest) => other.signDigest(digest),
                },
            }),
        ).rejects.toThrow(/does not match/)
        const small = await externalSigner(
            await identity(9, root.cert, root.key, undefined, 1024),
        )
        await expect(
            signGeneratedPdf(source, { level: 'B-B', signer: small }),
        ).rejects.toThrow(/2048/)
    })
    test('rejects profile-bearing and encrypted inputs before signing', async () => {
        await expect(
            signGeneratedPdf(archival, { level: 'B-B', signer }),
        ).rejects.toThrow(/PDF\/A/)
        await expect(
            signGeneratedPdf(accessible, { level: 'B-B', signer }),
        ).rejects.toThrow(/PDF\/UA/)
        const protectedPdf = await PDF.load(source)
        protectedPdf.setProtection({
            ownerPassword: 'disposable-test',
            userPassword: '',
        })
        await expect(
            signGeneratedPdf(await protectedPdf.save(), {
                level: 'B-B',
                signer,
            }),
        ).rejects.toThrow(/encrypted/)
    })
    test('rejects a signature field name that collides with an ordinary form field', async () => {
        const pdf = await PDF.load(source)
        pdf.getOrCreateForm().createTextField('RentnerPDFSignature')
        await expect(
            signGeneratedPdf(await pdf.save(), { level: 'B-B', signer }),
        ).rejects.toThrow(/field name is already in use/)
    })
    test('propagates a timestamp service failure and rejects a damaged token signature', async () => {
        await expect(
            stamp([root.certificate], () =>
                Promise.reject(new Error('TSA unavailable')),
            ),
        ).rejects.toThrow('TSA unavailable')
        await expect(
            stamp([root.certificate], async (value) => {
                const token = await timestamp(value, tsa)
                token[token.length - 1]! ^= 1
                return token
            }),
        ).rejects.toThrow()
    })
    test('rejects a missing trust anchor, wrong imprint, wrong trust chain, invalid EKU and wrong ESS certificate digest', async () => {
        await expect(
            stamp([], (value) => timestamp(value, tsa)),
        ).rejects.toThrow(/trust anchors/)
        await expect(
            stamp([root.certificate], () => timestamp(new Uint8Array(32), tsa)),
        ).rejects.toThrow(/imprint/)
        await expect(
            stamp([leaf.certificate], (value) => timestamp(value, tsa)),
        ).rejects.toThrow()
        const badEku = await identity(4, root.cert, root.key, [
            timestampEku,
            '1.3.6.1.5.5.7.3.1',
        ])
        await expect(
            stamp([root.certificate], (value) => timestamp(value, badEku)),
        ).rejects.toThrow(/scoped exclusively/)
        await expect(
            stamp([root.certificate], (value) => timestamp(value, tsa, true)),
        ).rejects.toThrow(/certificate digest/)
    })
})
