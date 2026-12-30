/**
 * The form of a password that PDF hashes, without the checks of SASLprep
 * (RFC 4013): all kinds of spaces are the same, invisible characters do not
 * count, and characters that look the same are the same. ASCII stays as it is.
 */
export function normalizePassword(password: string): string {
    return password
        .replace(/[\u00a0\u1680\u2000-\u200b\u202f\u205f\u3000]/gu, ' ')
        .replace(
            /\p{Variation_Selector}|\u00ad|\u034f|\u1806|\u200c|\u200d|\u2060|\ufeff/gu,
            '',
        )
        .normalize('NFKC')
}
