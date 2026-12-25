import type { PdfAnnotation } from './Types/viewer.types.ts'

function words(...values: number[]) {
    return new Uint32Array(values)
}

function numbers(path: string, ...values: number[]) {
    if (!values.every(Number.isFinite))
        throw new TypeError(`${path} must have finite coordinates`)
    return new Float32Array(values)
}

/**
 * Checks annotations and writes them as the `annotated_pdf` of the PDF reader
 * takes them: in the byte order of WebAssembly, which every browser runs on.
 */
export function encodeAnnotations(
    annotations: readonly PdfAnnotation[],
    checkPage: (index: number) => void,
): Blob | undefined {
    if (annotations.length === 0) return undefined
    const encoder = new TextEncoder()
    const parts = annotations.flatMap((annotation, i) => {
        const path = `annotations[${i}]`
        const { type, pageIndex } = annotation
        checkPage(pageIndex)
        if (type === 'comment') {
            const text = encoder.encode(annotation.text)
            return [
                words(1, pageIndex),
                numbers(path, annotation.x, annotation.y),
                words(text.length),
                text,
            ]
        }
        const { boxes } = annotation
        if (
            !boxes.length ||
            boxes.some((box) => !(box.width > 0 && box.height > 0))
        )
            throw new TypeError(`${path} must have boxes with a size`)
        return [
            words(0, pageIndex, boxes.length),
            ...boxes.map((box) =>
                numbers(
                    path,
                    box.x,
                    box.y,
                    box.width,
                    box.height,
                    box.angle ?? 0,
                ),
            ),
        ]
    })
    return new Blob(parts)
}
