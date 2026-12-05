import { constants, createPrivateKey, privateEncrypt } from 'node:crypto'
import {
    BitString,
    Integer,
    ObjectIdentifier,
    OctetString,
    Sequence,
    Utf8String,
} from 'asn1js'
import {
    AlgorithmIdentifier,
    Attribute,
    AttributeTypeAndValue,
    BasicConstraints,
    Certificate,
    ContentInfo,
    EncapsulatedContentInfo,
    ExtKeyUsage,
    Extension,
    IssuerAndSerialNumber,
    MessageImprint,
    SignedAndUnsignedAttributes,
    SignedData,
    SignerInfo,
    TSTInfo,
    id_ContentType_SignedData,
    id_eContentType_TSTInfo,
} from 'pkijs'

export async function identity(
    serial: number,
    issuer?: Certificate,
    issuerKey?: CryptoKey,
    purposes?: string[],
    bits = 2048,
) {
    const keys = await crypto.subtle.generateKey(
        {
            name: 'RSASSA-PKCS1-v1_5',
            modulusLength: bits,
            publicExponent: new Uint8Array([1, 0, 1]),
            hash: 'SHA-256',
        },
        true,
        ['sign', 'verify'],
    )
    const cert = new Certificate({
        version: 2,
        serialNumber: new Integer({ value: serial }),
    })
    cert.subject.typesAndValues.push(
        new AttributeTypeAndValue({
            type: '2.5.4.3',
            value: new Utf8String({
                value: 'Disposable test identity ' + serial,
            }),
        }),
    )
    cert.issuer = issuer?.subject ?? cert.subject
    cert.notBefore.value = new Date(Date.now() - 86400000)
    cert.notAfter.value = new Date(Date.now() + 86400000)
    await cert.subjectPublicKeyInfo.importKey(keys.publicKey)
    cert.extensions = [
        new Extension({
            extnID: '2.5.29.19',
            critical: true,
            extnValue: new BasicConstraints({ cA: !issuer })
                .toSchema()
                .toBER(false),
        }),
        new Extension({
            extnID: '2.5.29.15',
            critical: true,
            extnValue: new BitString({
                valueHex: new Uint8Array([issuer ? 0x80 : 0x06]).buffer,
            }).toBER(false),
        }),
    ]
    if (purposes)
        cert.extensions.push(
            new Extension({
                extnID: '2.5.29.37',
                critical: true,
                extnValue: new ExtKeyUsage({ keyPurposes: purposes })
                    .toSchema()
                    .toBER(false),
            }),
        )
    await cert.sign(issuerKey ?? keys.privateKey, 'SHA-256')
    return {
        cert,
        certificate: new Uint8Array(cert.toSchema(true).toBER(false)),
        key: keys.privateKey,
    }
}

type Identity = Awaited<ReturnType<typeof identity>>

export async function externalSigner(owner: Identity) {
    const key = createPrivateKey({
        key: Buffer.from(await crypto.subtle.exportKey('pkcs8', owner.key)),
        format: 'der',
        type: 'pkcs8',
    })
    return {
        certificate: owner.certificate,
        async signDigest(digest: Uint8Array) {
            // Simulate an HSM accepting a digest instead of a message.
            const info = Buffer.from(
                '3031300d060960864801650304020105000420',
                'hex',
            )
            return privateEncrypt(
                { key, padding: constants.RSA_PKCS1_PADDING },
                Buffer.concat([info, digest]),
            )
        },
    }
}

export async function timestamp(
    digest: Uint8Array,
    authority: Identity,
    invalidBinding = false,
) {
    const imprint = new MessageImprint({
        hashAlgorithm: new AlgorithmIdentifier({
            algorithmId: '2.16.840.1.101.3.4.2.1',
        }),
        hashedMessage: new OctetString({
            valueHex: new Uint8Array(digest).buffer,
        }),
    })
    const info = new TSTInfo({
        version: 1,
        policy: '1.2.3.4',
        messageImprint: imprint,
        serialNumber: new Integer({ value: 1 }),
        genTime: new Date(),
    })
        .toSchema()
        .toBER(false)
    const certHash = invalidBinding
        ? new ArrayBuffer(32)
        : await crypto.subtle.digest('SHA-256', authority.certificate)
    const certId = new Sequence({
        value: [new OctetString({ valueHex: certHash })],
    })
    const signer = new SignerInfo({
        version: 1,
        sid: new IssuerAndSerialNumber({
            issuer: authority.cert.issuer,
            serialNumber: authority.cert.serialNumber,
        }),
        signedAttrs: new SignedAndUnsignedAttributes({
            type: 0,
            attributes: [
                new Attribute({
                    type: '1.2.840.113549.1.9.3',
                    values: [
                        new ObjectIdentifier({
                            value: id_eContentType_TSTInfo,
                        }),
                    ],
                }),
                new Attribute({
                    type: '1.2.840.113549.1.9.4',
                    values: [
                        new OctetString({
                            valueHex: await crypto.subtle.digest(
                                'SHA-256',
                                info,
                            ),
                        }),
                    ],
                }),
                new Attribute({
                    type: '1.2.840.113549.1.9.16.2.47',
                    values: [
                        new Sequence({
                            value: [new Sequence({ value: [certId] })],
                        }),
                    ],
                }),
            ],
        }),
    })
    const encapsulated = new EncapsulatedContentInfo({
        eContentType: id_eContentType_TSTInfo,
    })
    encapsulated.eContent = new OctetString({ valueHex: info })
    const cms = new SignedData({
        version: 3,
        encapContentInfo: encapsulated,
        certificates: [authority.cert],
        signerInfos: [signer],
    })
    await cms.sign(authority.key, 0, 'SHA-256')
    return new Uint8Array(
        new ContentInfo({
            contentType: id_ContentType_SignedData,
            content: cms.toSchema(),
        })
            .toSchema()
            .toBER(false),
    )
}
