// The parts of a page that downloads and prints use, without a browser.

/** A link that saves the file of its URL when it is clicked. */
class DownloadLink {
    href = ''
    download = ''
    isConnected = false
    readonly #downloads: Download[]

    constructor(downloads: Download[]) {
        this.#downloads = downloads
    }

    click(): void {
        if (!this.isConnected) return
        this.#downloads.push({ name: this.download, file: read(this.href) })
    }

    remove(): void {
        this.isConnected = false
    }
}

class PrintWindow extends EventTarget {
    printed = 0

    focus(): void {}

    print(): void {
        this.printed++
    }
}

export class PrintFrame extends EventTarget {
    title = ''
    isConnected = false
    readonly style = { cssText: '' }
    contentWindow: PrintWindow | null = new PrintWindow()
    /** The bytes the frame shows. */
    file: Promise<Uint8Array> | undefined

    set src(url: string) {
        this.file = read(url)
    }

    remove(): void {
        this.isConnected = false
    }
}

interface Download {
    readonly name: string
    readonly file: Promise<Uint8Array>
}

async function read(url: string): Promise<Uint8Array> {
    return (await fetch(url)).bytes()
}

/** Gives the page a `document` while `run` uses it. */
export async function withPageDocument(
    run: (page: {
        readonly downloads: readonly Download[]
        readonly frames: readonly PrintFrame[]
        /** Lets the page take no more elements. */
        readonly refuse: (error: Error) => void
    }) => Promise<void>,
): Promise<void> {
    const downloads: Download[] = []
    const frames: PrintFrame[] = []
    let refusal: Error | undefined
    const value = {
        createElement: (tag: 'a' | 'iframe') =>
            tag === 'a' ? new DownloadLink(downloads) : new PrintFrame(),
        body: {
            appendChild(child: DownloadLink | PrintFrame) {
                if (refusal !== undefined) throw refusal
                child.isConnected = true
                if (child instanceof PrintFrame) frames.push(child)
            },
        },
    }
    const last = Object.getOwnPropertyDescriptor(globalThis, 'document')
    Object.defineProperty(globalThis, 'document', { value, configurable: true })
    try {
        await run({
            downloads,
            frames,
            refuse: (error) => {
                refusal = error
            },
        })
    } finally {
        if (last === undefined) Reflect.deleteProperty(globalThis, 'document')
        else Object.defineProperty(globalThis, 'document', last)
    }
}
