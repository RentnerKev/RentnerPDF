import type { DocumentInput } from '@rentnerkev/pdf'
import type { PreviewRender } from '@rentnerkev/pdf/react'
import { useEffect, useState } from 'react'
import { pdfEngine } from '../../pdf/engine.ts'
import { comparisons, letterhead } from '../documents.ts'

const registerEmoji = async (): Promise<void> => {
    // The check copies this font of the repository into `public`.
    const font = await fetch('/NotoColorEmoji-COLRv1-Subset.ttf')
    await (await pdfEngine()).registerFont(await font.arrayBuffer())
}

export interface Comparison {
    readonly input: DocumentInput
    readonly pdf: Uint8Array
}

export const renderComparison: PreviewRender<DocumentInput> = async (
    input,
    options,
) => (await pdfEngine()).renderPreview(input, options)

const photo = async (): Promise<Uint8Array> => {
    const canvas = new OffscreenCanvas(240, 160)
    const context = canvas.getContext('2d')!
    const gradient = context.createLinearGradient(0, 0, 240, 160)
    gradient.addColorStop(0, '#f59e0b')
    gradient.addColorStop(1, '#1d4ed8')
    context.fillStyle = gradient
    context.fillRect(0, 0, 240, 160)
    context.fillStyle = 'white'
    context.fillRect(100, 60, 40, 40)
    return new Uint8Array(await (await canvas.convertToBlob()).arrayBuffer())
}

/** The document of `?compare=<name>` and its exported PDF. */
export function useComparison(name: string): Comparison | undefined {
    const [comparison, setComparison] = useState<Comparison>()
    useEffect(() => {
        const prepare = async () => {
            const build = Object.entries(comparisons).find(
                ([key]) => key === name,
            )?.[1]
            if (build === undefined) throw new Error(`No document ${name}`)
            const renderer = await pdfEngine()
            if (name === 'emoji') await registerEmoji()
            const input = build({
                photo: await photo(),
                letterhead: await renderer.render(letterhead()),
            })
            setComparison({ input, pdf: await renderer.render(input) })
        }
        void prepare()
    }, [name])
    return comparison
}
