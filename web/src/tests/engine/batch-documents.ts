// Documents for the batch, stream, cancellation and concurrency tests.
import { type DocumentInput, image } from '../../index.ts'

/** A one-page document that says `label`. */
export function labelDocument(label: string): DocumentInput {
    return {
        pages: [{ children: [{ t: 'text', text: label }] }],
    }
}

/**
 * A long document like a statement: `paragraphs` paragraphs (about 45 per
 * A4 page) with positions, a repeated label and longer notes.
 */
export function longDocument(paragraphs: number): DocumentInput {
    return {
        pages: [
            {
                size: 'A4',
                className: 'p-12',
                children: Array.from({ length: paragraphs }, (_, index) => ({
                    t: 'text' as const,
                    className: 'text-sm',
                    text:
                        index % 10 === 4
                            ? 'Subtotal carried forward'
                            : index % 10 === 9
                              ? `Note ${index}: the delivery was checked on arrival; the goods were complete and undamaged.`
                              : `Position ${index % 40}: ${(index % 7) + 1} × article ${index % 13} à ${(index % 90) + 10},${String(index % 100).padStart(2, '0')} €`,
                })),
            },
        ],
    }
}

/** A document the engine refuses: its image bytes are no image. */
export function brokenDocument(): DocumentInput {
    return {
        pages: [{ children: [image({ src: new Uint8Array([0, 1, 2, 3]) })] }],
    }
}

/** Polls `condition` every few milliseconds until it holds or `ms` pass. */
export async function eventually(
    condition: () => boolean,
    ms: number,
): Promise<boolean> {
    const end = performance.now() + ms
    while (!condition()) {
        if (performance.now() > end) return false
        // eslint-disable-next-line no-await-in-loop -- polling waits between checks
        await new Promise((resolve) => setTimeout(resolve, 5))
    }
    return true
}
