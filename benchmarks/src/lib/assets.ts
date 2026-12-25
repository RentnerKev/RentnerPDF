import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { dirname, join } from 'node:path'
import type { Assets, FontFile } from '../adapters/Types/adapter.types.ts'
import type { ScenarioId } from '../scenarios/Types/scenario.types.ts'
import { encodeRgbPng } from './png.ts'

// Roboto (Apache-2.0) ships as TTF files inside pdfmake; every library reads these same files.
const robotoDir = join(
    dirname(createRequire(import.meta.url).resolve('pdfmake/package.json')),
    'fonts',
    'Roboto',
)

async function fontFile(name: string): Promise<FontFile> {
    const path = join(robotoDir, name)
    return { path, bytes: new Uint8Array(await readFile(path)) }
}

function fixtureFont(name: string): Promise<Uint8Array> {
    return readFile(new URL(`../../../fixtures/fonts/${name}`, import.meta.url))
}

export function loadArabicFont(): Promise<Uint8Array> {
    return fixtureFont('NotoNaskhArabic-Regular.ttf')
}

function logoPng(): Uint8Array {
    return encodeRgbPng(240, 72, (x, y) => {
        if (x >= 24 && x < 72 && y >= 18 && y < 54) return [255, 255, 255]
        return y > 60 ? [13, 148, 136] : [15, 118, 110]
    })
}

export async function loadAssets(scenario?: ScenarioId): Promise<Assets> {
    const [regular, bold, typographyFonts] = await Promise.all([
        fontFile('Roboto-Regular.ttf'),
        fontFile('Roboto-Medium.ttf'),
        scenario === 's6'
            ? Promise.all([
                  loadArabicFont(),
                  fixtureFont('NotoSansSC-Subset.otf'),
                  fixtureFont('NotoColorEmoji-COLRv1-Subset.ttf'),
              ])
            : undefined,
    ])
    return {
        fonts: { regular, bold },
        ...(typographyFonts === undefined ? {} : { typographyFonts }),
        logo: { png: logoPng(), widthPt: 120, heightPt: 36 },
    }
}
