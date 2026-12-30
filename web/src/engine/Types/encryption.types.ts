/**
 * What a reader should allow in a PDF that was opened with its user password,
 * or without one. Everything is allowed that is not named here, except that
 * `fillForms` follows `annotate` and `assemble` follows `modify`.
 *
 * Readers are only asked to follow this: other programs can ignore it. Only a
 * `userPassword` keeps the content secret.
 */
export interface PdfPermissions {
    /** Printing, or only a print of low quality. */
    readonly print?: boolean | 'low-resolution'
    /** Copying text and images. Screen readers can always read the text. */
    readonly copy?: boolean
    /**
     * Changing the content. It also decides about `assemble`, unless that is
     * set.
     */
    readonly modify?: boolean
    /**
     * Adding and changing comments. It also decides about `fillForms`, unless
     * that is set.
     */
    readonly annotate?: boolean
    /**
     * Filling in form fields. Whoever may comment may fill in as well, so
     * `false` needs `annotate: false`.
     */
    readonly fillForms?: boolean
    /**
     * Inserting, deleting and turning pages, and changing bookmarks. Whoever
     * may change the content may do this as well, so `false` needs
     * `modify: false`.
     */
    readonly assemble?: boolean
}

/**
 * Protects a PDF with a password. Its text, images, fonts, attachments,
 * bookmarks and metadata are encrypted with AES-256 (ISO 32000-2), which
 * readers know since Acrobat X from 2010.
 *
 * ```ts
 * const pdf = await engine.render(<Payslip employee={employee} />, {
 *     encryption: { userPassword: employee.pdfPassword },
 * })
 * ```
 *
 * PDF/A forbids encryption, and with it ZUGFeRD and Factur-X: such a document
 * fails with `STANDARD_VIOLATION` before it renders. The bytes of the PDF
 * differ each time, because every file gets keys of its own.
 */
export interface PdfEncryption {
    /**
     * Opens the PDF. Without it, everybody can open the PDF, and the
     * `permissions` are only a request. At most 127 bytes in UTF-8.
     */
    readonly userPassword?: string
    /**
     * Opens the PDF with all permissions, also to change them. Needed as soon
     * as `permissions` forbids something, and different from `userPassword`
     * then. Without it, the user password opens the PDF with all permissions.
     */
    readonly ownerPassword?: string
    /** What readers should allow without the owner password. */
    readonly permissions?: PdfPermissions
}
