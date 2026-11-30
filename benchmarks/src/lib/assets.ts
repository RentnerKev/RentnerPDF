import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { dirname, join } from 'node:path'
import type { Assets, FontFile } from '../adapters/Types/adapter.ts'
import { encodeRgbPng } from './png.ts'

// Roboto (Apache-2.0) ships as TTF files inside pdfmake; every library reads these same files.
const robotoDir = join(
    dirname(createRequire(import.meta.url).resolve('pdfmake/package.json')),
    'fonts',
    'Roboto',
)

const fontFile = async (name: string): Promise<FontFile> => {
    const path = join(robotoDir, name)
    return { path, bytes: new Uint8Array(await readFile(path)) }
}

const logoPng = (): Uint8Array =>
    encodeRgbPng(240, 72, (x, y) => {
        if (x >= 24 && x < 72 && y >= 18 && y < 54) return [255, 255, 255]
        return y > 60 ? [13, 148, 136] : [15, 118, 110]
    })

export const loadAssets = async (): Promise<Assets> => {
    const [regular, bold] = await Promise.all([
        fontFile('Roboto-Regular.ttf'),
        fontFile('Roboto-Medium.ttf'),
    ])
    return {
        fonts: { regular, bold },
        logo: { png: logoPng(), widthPt: 120, heightPt: 36 },
    }
}
