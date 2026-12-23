// Limits that the parts of the viewer share.

/**
 * The most PDF data the viewer reads, and the most that all PDFs of a merge
 * have together.
 */
export const maxPdfBytes = 128 * 1024 * 1024

/** The size of the parts in which the viewer requests a large PDF. */
export const blockSize = 256 * 1024
