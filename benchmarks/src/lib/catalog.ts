import { existsSync } from 'node:fs'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { encodeJpeg } from './jpeg.ts'
import { encodeRgbaPng, type Rgb } from './png.ts'
import { random } from './random.ts'

// The S5 inputs: 50 landscape photos (JPEG, 320 × 240) and 20 icons with
// soft alpha edges (PNG, RGBA, 240 × 180), drawn procedurally from a fixed
// seed. Encoding them takes about a second, so the orchestrator writes them
// once to results/inputs/ (git-ignored) and every child process reads the
// same files: all libraries get byte-identical inputs (fairness rule 2).

export const PHOTO_COUNT = 50
export const ICON_COUNT = 20
const PHOTO_SIZE = [320, 240] as const
const ICON_SIZE = [240, 180] as const

/** Bump when the images change, so stale cached files are not reused. */
const VERSION = 1
const directory = fileURLToPath(
    new URL(`../../results/inputs/s5-v${VERSION}/`, import.meta.url),
)

export interface CatalogImages {
    readonly photos: readonly Uint8Array[]
    readonly icons: readonly Uint8Array[]
}

function mix(a: Rgb, b: Rgb, t: number): Rgb {
    return [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

function clamp(value: number): number {
    return Math.max(0, Math.min(255, Math.round(value)))
}

/** A landscape: sky gradient, sun, two hill lines and grain. */
function photo(index: number): Uint8Array {
    const next = random(2026 + index)
    const hue = next()
    const skyTop: Rgb = [40 + 80 * hue, 90 + 60 * next(), 170 + 70 * next()]
    const skyBottom: Rgb = [230, 200 + 40 * next(), 170 + 60 * hue]
    const hills: Rgb = [40 + 60 * next(), 110 + 60 * next(), 50 + 40 * next()]
    const far: Rgb = mix(hills, skyBottom, 0.5)
    const [width, height] = PHOTO_SIZE
    const sun = [width * (0.2 + 0.6 * next()), height * (0.15 + 0.25 * next())]
    const phase = next() * Math.PI * 2
    const grain = random(9000 + index)
    return encodeJpeg(width, height, (x, y) => {
        const farLine =
            height * 0.55 + Math.sin(x / 37 + phase) * 14 + Math.sin(x / 11) * 3
        const nearLine =
            height * 0.72 +
            Math.sin(x / 53 + phase * 2) * 18 +
            Math.cos(x / 7) * 2
        let color: Rgb
        if (y > nearLine)
            color = mix(hills, [20, 50, 20], (y - nearLine) / height)
        else if (y > farLine) color = far
        else {
            const distance = Math.hypot(x - (sun[0] ?? 0), y - (sun[1] ?? 0))
            color =
                distance < 18
                    ? [255, 236, 170]
                    : mix(skyTop, skyBottom, y / farLine)
        }
        const noise = (grain() - 0.5) * 18
        return [
            clamp(color[0] + noise),
            clamp(color[1] + noise),
            clamp(color[2] + noise),
        ]
    })
}

/** A rounded badge with a soft, partly transparent edge and a stripe. */
function icon(index: number): Uint8Array {
    const next = random(4242 + index)
    const fill: Rgb = [60 + 180 * next(), 60 + 180 * next(), 60 + 180 * next()]
    const [width, height] = ICON_SIZE
    const radius = 70 + 10 * next()
    return encodeRgbaPng(width, height, (x, y) => {
        const distance = Math.hypot(x - width / 2, y - height / 2)
        const edge = Math.max(0, Math.min(1, (radius - distance) / 10))
        const stripe = Math.abs(x - y - 30 + index * 3) < 12 ? 0.55 : 1
        return [
            clamp(fill[0] * stripe),
            clamp(fill[1] * stripe),
            clamp(fill[2]),
            clamp(255 * edge * (x < width / 2 ? 1 : 0.7)),
        ]
    })
}

function name(kind: 'photo' | 'icon', index: number): string {
    return `${kind}-${String(index + 1).padStart(2, '0')}.${kind === 'photo' ? 'jpg' : 'png'}`
}

function files(): string[] {
    return [
        ...Array.from({ length: PHOTO_COUNT }, (_, index) =>
            name('photo', index),
        ),
        ...Array.from({ length: ICON_COUNT }, (_, index) =>
            name('icon', index),
        ),
    ]
}

/**
 * Marks a complete set of images. A run killed while it writes them leaves
 * empty or truncated files but no marker, so the next run writes them again.
 */
const COMPLETE = 'complete'

/** Writes the S5 images to results/inputs/ unless they are there already. */
async function writeCatalogImages(target: string = directory): Promise<void> {
    const marker = join(target, COMPLETE)
    // Reading the marker rather than checking that it exists keeps the
    // check and the later rewrite from racing on the same path.
    const complete = await readFile(marker).then(
        () => true,
        () => false,
    )
    if (complete && files().every((file) => existsSync(join(target, file))))
        return
    await mkdir(target, { recursive: true })
    await rm(marker, { force: true })
    await Promise.all([
        ...Array.from({ length: PHOTO_COUNT }, (_, index) =>
            writeFile(join(target, name('photo', index)), photo(index)),
        ),
        ...Array.from({ length: ICON_COUNT }, (_, index) =>
            writeFile(join(target, name('icon', index)), icon(index)),
        ),
    ])
    await writeFile(marker, '')
}

async function readImages(
    target: string,
    kind: 'photo' | 'icon',
    count: number,
): Promise<Uint8Array[]> {
    return Promise.all(
        Array.from(
            { length: count },
            async (_, index) =>
                new Uint8Array(await readFile(join(target, name(kind, index)))),
        ),
    )
}

/** Reads the S5 images, generating them first if needed. */
export async function loadCatalogImages(
    target: string = directory,
): Promise<CatalogImages> {
    await writeCatalogImages(target)
    const [photos, icons] = await Promise.all([
        readImages(target, 'photo', PHOTO_COUNT),
        readImages(target, 'icon', ICON_COUNT),
    ])
    return { photos, icons }
}

/** For tests: one generated photo and icon, without the file cache. */
export function sampleImages(): CatalogImages {
    return {
        photos: [photo(0)],
        icons: [icon(0)],
    }
}
