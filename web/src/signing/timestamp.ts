import type { BaseBlock, ObjectIdentifier, OctetString, Sequence } from 'asn1js'
import {
    AlgorithmIdentifier,
    Certificate,
    ContentInfo,
    ExtKeyUsage,
    IssuerSerial,
    SignedData,
    TSTInfo,
    id_ContentType_SignedData,
    id_eContentType_TSTInfo,
    id_ExtKeyUsage,
} from 'pkijs'
import { equalBytes } from '../engine/bytes.ts'

const sha256 = '2.16.840.1.101.3.4.2.1'
const essV1 = '1.2.840.113549.1.9.16.2.12'
const essV2 = '1.2.840.113549.1.9.16.2.47'

function isSequence(node: BaseBlock | undefined): node is Sequence {
    return node?.idBlock.tagClass === 1 && node.idBlock.tagNumber === 16
}

function isOctetString(node: BaseBlock | undefined): node is OctetString {
    return node?.idBlock.tagClass === 1 && node.idBlock.tagNumber === 4
}

function sequence(node: BaseBlock | undefined) {
    if (!isSequence(node))
        throw new Error('Invalid timestamp signing-certificate attribute')
    return node.valueBlock.value
}

async function checkCertificateBinding(
    cms: SignedData,
    certificate: Certificate,
) {
    const attributes = cms.signerInfos[0]?.signedAttrs?.attributes ?? []
    const bindings = attributes.filter(
        (attribute) => attribute.type === essV1 || attribute.type === essV2,
    )
    if (!bindings.length)
        throw new Error(
            'Timestamp must identify its signer in signed ESS attributes',
        )
    await Promise.all(
        bindings.map(async (binding) => {
            if (binding.values.length !== 1)
                throw new Error(
                    'Invalid timestamp signing-certificate attribute',
                )
            const [certificates] = sequence(binding.values[0])
            const [first] = sequence(certificates)
            const parts = sequence(first)
            const explicitHash =
                binding.type === essV2 && parts[0]?.idBlock.tagNumber === 16
            const algorithm = explicitHash
                ? new AlgorithmIdentifier({ schema: parts[0] }).algorithmId
                : sha256
            if (algorithm !== sha256)
                throw new Error('Timestamp ESSCertIDv2 must use SHA-256')
            const hash = parts[explicitHash ? 1 : 0]
            if (!isOctetString(hash))
                throw new Error('Invalid timestamp certificate digest')
            // RFC 2634 defines SHA-1 specifically for the ESSCertID v1 identifier.
            const digest = await crypto.subtle.digest(
                binding.type === essV1 ? 'SHA-1' : 'SHA-256',
                certificate.toSchema().toBER(false),
            )
            if (
                !equalBytes(
                    new Uint8Array(digest),
                    new Uint8Array(hash.getValue()),
                )
            ) {
                throw new Error(
                    'Timestamp signing-certificate digest does not match',
                )
            }
            const identifier = parts[explicitHash ? 2 : 1]
            if (identifier) {
                const issuer = new IssuerSerial({ schema: identifier })
                if (
                    !issuer.serialNumber.isEqual(certificate.serialNumber) ||
                    !issuer.issuer.names.some(
                        (name) =>
                            name.type === 4 &&
                            certificate.issuer.isEqual(name.value),
                    )
                ) {
                    throw new Error(
                        'Timestamp signer issuer or serial number does not match',
                    )
                }
            }
        }),
    )
}

export async function verifyTimestamp(
    token: Uint8Array,
    digest: Uint8Array,
    signature: Uint8Array<ArrayBuffer>,
    trust: Certificate[],
) {
    const envelope = ContentInfo.fromBER(token)
    if (envelope.contentType !== id_ContentType_SignedData)
        throw new Error('Expected CMS SignedData timestamp')
    const cms = new SignedData({ schema: envelope.content })
    const { eContent, eContentType } = cms.encapContentInfo
    if (
        eContentType !== id_eContentType_TSTInfo ||
        !eContent ||
        cms.signerInfos.length !== 1
    ) {
        throw new Error('Expected one RFC 3161 timestamp signer')
    }
    const attributes = cms.signerInfos[0]?.signedAttrs?.attributes ?? []
    const types = attributes.filter(
        (attribute) => attribute.type === '1.2.840.113549.1.9.3',
    )
    const signedType: ObjectIdentifier | undefined = types[0]?.values[0]
    const hashes = attributes.filter(
        (attribute) => attribute.type === '1.2.840.113549.1.9.4',
    )
    if (
        types.length !== 1 ||
        types[0]?.values.length !== 1 ||
        signedType?.idBlock.tagNumber !== 6 ||
        signedType.valueBlock.toString() !== id_eContentType_TSTInfo ||
        hashes.length !== 1 ||
        hashes[0]?.values.length !== 1
    ) {
        throw new Error(
            'Invalid signed timestamp content type or digest attribute',
        )
    }
    const { version, messageImprint } = TSTInfo.fromBER(eContent.getValue())
    if (
        version !== 1 ||
        messageImprint.hashAlgorithm.algorithmId !== sha256 ||
        !equalBytes(
            new Uint8Array(messageImprint.hashedMessage.getValue()),
            digest,
        )
    ) {
        throw new Error('Timestamp imprint does not match the signature')
    }
    const result = await cms.verify({
        signer: 0,
        data: signature.buffer,
        trustedCerts: trust,
        checkChain: true,
        passedWhenNotRevValues: true,
        extendedMode: true,
    })
    const certificate = result.signerCertificate
    const usage = certificate?.extensions?.find(
        (extension) => extension.extnID === id_ExtKeyUsage,
    )
    if (
        !result.signatureVerified ||
        !result.signerCertificateVerified ||
        !certificate ||
        !usage?.critical
    ) {
        throw new Error(
            'Timestamp signature, certificate trust or critical EKU could not be verified',
        )
    }
    const purposes = ExtKeyUsage.fromBER(usage.extnValue.getValue()).keyPurposes
    if (purposes.length !== 1 || purposes[0] !== '1.3.6.1.5.5.7.3.8') {
        throw new Error(
            'Timestamp certificate must be scoped exclusively to timestamp signing',
        )
    }
    await checkCertificateBinding(cms, certificate)
}
