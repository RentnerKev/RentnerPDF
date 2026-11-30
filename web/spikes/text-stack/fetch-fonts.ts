// Spike B: downloads the corpus fonts into core/spikes/text-stack/fonts
// (git-ignored). Usage: bun web/spikes/text-stack/fetch-fonts.ts
//
// Every file is pinned to a commit and verified with SHA-256 before anything is
// written. Downloads only use the fixed HTTPS URLs below and are written to a
// fresh temporary file that is renamed into place. All fonts are licensed under
// the SIL Open Font License 1.1; the license texts are fetched next to them.
import { createHash, randomUUID } from 'node:crypto'
import {
    closeSync,
    openSync,
    readFileSync,
    renameSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

type PinnedFile = {
    readonly name: string
    readonly url: string
    readonly sha256: string
}

const notoFonts =
    'https://raw.githubusercontent.com/notofonts/notofonts.github.io/7a35fe3411ec512a8a0ed9f9e7ace74a24ea3444'
const notoCjk =
    'https://raw.githubusercontent.com/notofonts/noto-cjk/f8d157532fbfaeda587e826d4cd5b21a49186f7c'
const notoEmoji =
    'https://raw.githubusercontent.com/googlefonts/noto-emoji/99701e07d3d1fe1bdbcdb14964547f0fd592966f'

const files: readonly PinnedFile[] = [
    {
        name: 'NotoSans-Regular.ttf',
        url: `${notoFonts}/fonts/NotoSans/unhinted/ttf/NotoSans-Regular.ttf`,
        sha256: 'f3961a9cde016d41a4879aecda1474d3a36d6bf54fa0e4643de029cc2248b0e8',
    },
    {
        name: 'NotoSerif-Regular.ttf',
        url: `${notoFonts}/fonts/NotoSerif/unhinted/ttf/NotoSerif-Regular.ttf`,
        sha256: 'a15cfbbc1539d707115111d672d590a3d70d4f74b4c0a315956da20ae19a14e1',
    },
    {
        name: 'NotoNaskhArabic-Regular.ttf',
        url: `${notoFonts}/fonts/NotoNaskhArabic/unhinted/ttf/NotoNaskhArabic-Regular.ttf`,
        sha256: 'c34fdbd98af4dbc45ca192a23d2eeb77032add83086f5fe32957d23b3f36b221',
    },
    {
        name: 'NotoSansHebrew-Regular.ttf',
        url: `${notoFonts}/fonts/NotoSansHebrew/unhinted/ttf/NotoSansHebrew-Regular.ttf`,
        sha256: '04272f5600d0ec816d31d0df73b23aa8d3501ea359ebe820da31c11ffcf00853',
    },
    {
        name: 'NotoSansDevanagari-Regular.ttf',
        url: `${notoFonts}/fonts/NotoSansDevanagari/unhinted/ttf/NotoSansDevanagari-Regular.ttf`,
        sha256: '9c7d935139ea6a1e6ad9dbac4f6d27ece1e04bca8123c8888d00a0f9df4724cd',
    },
    {
        name: 'NotoSansThai-Regular.ttf',
        url: `${notoFonts}/fonts/NotoSansThai/unhinted/ttf/NotoSansThai-Regular.ttf`,
        sha256: 'd4303fe9c63ebb72759ca8b6d2040c8ae81689f7d08d7b91c656154382b49313',
    },
    {
        name: 'NotoFonts-OFL.txt',
        url: `${notoFonts}/fonts/LICENSE`,
        sha256: 'f2095b08bed08b23a6fe26112fcd679a2bee3f002eef077eb05d215ed1051bd8',
    },
    {
        name: 'NotoSansSC-Regular.otf',
        url: `${notoCjk}/Sans/SubsetOTF/SC/NotoSansSC-Regular.otf`,
        sha256: 'faa6c9df652116dde789d351359f3d7e5d2285a2b2a1f04a2d7244df706d5ea9',
    },
    {
        name: 'NotoSansCJK-OFL.txt',
        url: `${notoCjk}/Sans/LICENSE`,
        sha256: '6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2',
    },
    {
        name: 'NotoColorEmoji.ttf',
        url: `${notoEmoji}/2D/fonts/NotoColorEmoji.ttf`,
        sha256: '15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44',
    },
    {
        name: 'NotoColorEmoji-OFL.txt',
        url: `${notoEmoji}/2D/fonts/LICENSE`,
        sha256: '6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2',
    },
]

const sha256 = (bytes: Uint8Array): string =>
    createHash('sha256').update(bytes).digest('hex')

/** Returns the file's bytes, or `undefined` if it does not exist yet. */
const readIfPresent = (path: string): Uint8Array | undefined => {
    try {
        return readFileSync(path)
    } catch (error) {
        if ((error as NodeJS.ErrnoException).code === 'ENOENT') {
            return undefined
        }
        throw error
    }
}

/** Fetches a pinned file and rejects unless its SHA-256 matches. */
const downloadVerified = async (file: PinnedFile): Promise<Uint8Array> => {
    if (new URL(file.url).protocol !== 'https:') {
        throw new Error(`${file.name}: only HTTPS downloads are allowed`)
    }
    const response = await fetch(file.url)
    if (!response.ok) {
        throw new Error(
            `${file.name}: HTTP ${response.status} from ${file.url}`,
        )
    }
    const bytes = new Uint8Array(await response.arrayBuffer())
    const actual = sha256(bytes)
    if (actual !== file.sha256) {
        throw new Error(
            `${file.name}: SHA-256 mismatch (expected ${file.sha256}, got ${actual})`,
        )
    }
    return bytes
}

/**
 * Writes verified bytes without a check-then-write race: the data goes into a
 * newly created temporary file (exclusive `wx` open, so an existing path is
 * never followed or overwritten) and is then renamed over the target.
 */
const writeAtomically = (target: string, bytes: Uint8Array): void => {
    const temporary = `${target}.${randomUUID()}.tmp`
    const descriptor = openSync(temporary, 'wx')
    try {
        writeFileSync(descriptor, bytes)
    } finally {
        closeSync(descriptor)
    }
    try {
        renameSync(temporary, target)
    } catch (error) {
        rmSync(temporary, { force: true })
        throw error
    }
}

const fetchPinned = async (
    file: PinnedFile,
    target: string,
): Promise<'cached' | 'downloaded'> => {
    const existing = readIfPresent(target)
    if (existing && sha256(existing) === file.sha256) {
        return 'cached'
    }
    writeAtomically(target, await downloadVerified(file))
    return 'downloaded'
}

const directory = resolve(
    dirname(fileURLToPath(import.meta.url)),
    '../../../core/spikes/text-stack/fonts',
)
const statuses = await Promise.all(
    files.map((file) => fetchPinned(file, join(directory, file.name))),
)
files.forEach((file, index) => {
    console.log(`${statuses[index]?.padEnd(10)} ${file.name}`)
})
