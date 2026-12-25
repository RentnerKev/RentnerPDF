import { Certificate } from 'pkijs'
import { fieldName, loadUnsigned, checkRevision } from './signing/revision.ts'
import { verifyTimestamp } from './signing/timestamp.ts'
import type { PdfSigningOptions } from './signing/Types/signing.types.ts'
export type {
    PdfDigestSigner,
    PdfTimestampAuthority,
    PdfSigningOptions,
} from './signing/Types/signing.types.ts'

/**
 * Append one invisible PAdES B-B or B-T approval signature to fresh, unencrypted
 * RentnerPDF output. PDF/A, PDF/UA, PDF/X and previously revised files are unsupported.
 * Install optional peers @libpdf/core 0.5.4 and pkijs 4.0.1 to use this entry.
 * Requires Web Crypto. All signing and transport belong to the supplied callbacks.
 * B-T checks the token imprint, CMS signature, timestamping EKU and certificate path
 * to the supplied anchors offline. Caller policy governs revocation and signer trust.
 */
export async function signGeneratedPdf(
    pdfBytes: Uint8Array,
    options: PdfSigningOptions,
): Promise<Uint8Array> {
    const source = new Uint8Array(pdfBytes)
    const { level, signer } = options
    if (level !== 'B-B' && level !== 'B-T')
        throw new Error('Supported PAdES levels are B-B and B-T')
    const certificate = new Uint8Array(signer.certificate)
    const certificateChain = signer.chain?.map((value) => new Uint8Array(value))
    const signDigest = signer.signDigest.bind(signer)
    const signingTime =
        options.signingTime === undefined
            ? new Date()
            : new Date(options.signingTime)
    if (!Number.isFinite(signingTime.getTime()))
        throw new Error('Invalid claimed signing time')
    const tsa = options.level === 'B-T' ? options.tsa : undefined
    const timestamp = tsa?.timestamp.bind(tsa)
    const trust =
        tsa?.trustedCertificates.map((value) =>
            Certificate.fromBER(new Uint8Array(value)),
        ) ?? []
    if (level === 'B-T' && (!timestamp || !trust.length))
        throw new Error(
            'B-T requires a timestamp authority and explicit trust anchors',
        )
    const pdf = await loadUnsigned(source)
    const publicKeyInfo = Certificate.fromBER(certificate).subjectPublicKeyInfo
    if (publicKeyInfo.algorithm.algorithmId !== '1.2.840.113549.1.1.1')
        throw new Error('Signing requires an RSA PKCS#1 v1.5 certificate')
    const algorithm = 'RSASSA-PKCS1-v1_5'
    const hash = 'SHA-256'
    const key = await crypto.subtle.importKey(
        'spki',
        publicKeyInfo.toSchema().toBER(false),
        { name: algorithm, hash },
        false,
        ['verify'],
    )
    if (
        !('modulusLength' in key.algorithm) ||
        typeof key.algorithm.modulusLength !== 'number' ||
        key.algorithm.modulusLength < 2048
    ) {
        throw new Error(
            'Signing requires an RSA certificate of 2048 bits or larger',
        )
    }
    let rawSignature: Uint8Array<ArrayBuffer> | undefined
    let timestampToken: Uint8Array | undefined
    const result = await pdf.sign({
        level,
        subFilter: 'ETSI.CAdES.detached',
        digestAlgorithm: hash,
        fieldName,
        signingTime,
        signer: {
            certificate,
            certificateChain,
            keyType: 'RSA',
            signatureAlgorithm: algorithm,
            async sign(data, digestAlgorithm) {
                if (digestAlgorithm !== hash)
                    throw new Error('Unexpected signature digest algorithm')
                const content = new Uint8Array(data)
                const digest = new Uint8Array(
                    await crypto.subtle.digest(hash, content),
                )
                const signature = new Uint8Array(await signDigest(digest))
                if (
                    !(await crypto.subtle.verify(
                        algorithm,
                        key,
                        signature,
                        content,
                    ))
                )
                    throw new Error(
                        'Caller signature does not match the signing certificate',
                    )
                rawSignature = signature
                return signature
            },
        },
        ...(timestamp && {
            timestampAuthority: {
                async timestamp(digest: Uint8Array, digestAlgorithm: string) {
                    if (digestAlgorithm !== hash || !rawSignature)
                        throw new Error(
                            'Unexpected timestamp digest algorithm or signing order',
                        )
                    const imprint = new Uint8Array(digest)
                    const token = new Uint8Array(
                        await timestamp(new Uint8Array(imprint)),
                    )
                    await verifyTimestamp(token, imprint, rawSignature, trust)
                    timestampToken = token
                    return token
                },
            },
        }),
    })
    if (
        !rawSignature ||
        (level === 'B-T' && !timestampToken) ||
        result.warnings.length
    )
        throw new Error(
            'The requested signature could not be completed cleanly',
        )
    await checkRevision(source, result.bytes, rawSignature, timestampToken)
    return result.bytes
}
