/** DER X.509 certificate and external SHA-256 RSA PKCS#1 v1.5 signing operation (at least 2048 bits). */
export interface PdfDigestSigner {
    readonly certificate: Uint8Array
    /** Optional DER intermediate certificates to embed alongside the signing certificate. */
    readonly chain?: readonly Uint8Array[]
    /** Sign this precomputed digest of the CMS signed attributes. Hashing it again yields an invalid signature. */
    signDigest(digest: Uint8Array): Promise<Uint8Array>
}

/**
 * Caller-provided RFC 3161 service with explicit DER X.509 trust anchors.
 * The token must contain its signer certificate, a critical EKU exclusively
 * for timestamping, and a signed ESSCertID or SHA-256 ESSCertIDv2 binding.
 * Provide any intermediates in the token. The library performs no network lookup.
 */
export interface PdfTimestampAuthority {
    readonly trustedCertificates: readonly Uint8Array[]
    /** Return the DER CMS TimeStampToken for this SHA-256 imprint of the signature value. */
    timestamp(digest: Uint8Array): Promise<Uint8Array>
}

export type PdfSigningOptions = {
    readonly signer: PdfDigestSigner
    /** Claimed signing time in the PDF signature dictionary. Defaults to the current time. */
    readonly signingTime?: Date
} & (
    | { readonly level: 'B-B' }
    | { readonly level: 'B-T'; readonly tsa: PdfTimestampAuthority }
)
