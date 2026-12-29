// Limits that the parts of the viewer share.

/**
 * The most PDF data the viewer reads, and the most that all PDFs of a merge
 * have together.
 */
export const maxPdfBytes = 128 * 1024 * 1024

/**
 * The size of the first and the last part of a PDF and of the parts for its
 * first page. They share the connection with the engine, so they are small.
 */
export const headSize = 64 * 1024

/** The size of the last part of a small PDF, whose table is short. */
export const minTailSize = 16 * 1024

/** The size of the parts for a stream, of which nothing else is needed. */
export const streamBlockSize = 4 * 1024

/** The size of the parts that later pages request. */
export const blockSize = 256 * 1024

/** A PDF up to this size loads completely once its first page is up. */
export const wholePdfBytes = 512 * 1024

/** The most that the viewer requests for a first page ahead of the engine. */
export const lookAheadBytes = 1024 * 1024
