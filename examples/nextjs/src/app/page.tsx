import Link from 'next/link'

export default function Home() {
    return (
        <div className="max-w-prose space-y-4 p-6">
            <h1 className="text-2xl font-bold">RentnerPDF with Next.js</h1>
            <p>
                <Link href="/viewer" className="underline">
                    PDF viewer
                </Link>{' '}
                opens an existing PDF.
            </p>
            <p>
                <Link href="/editor" className="underline">
                    Live preview
                </Link>{' '}
                shows the pages of an invoice while you edit it. The server lays
                them out.
            </p>
            <p>
                <Link href="/editor/local" className="underline">
                    Local preview
                </Link>{' '}
                is the same editor with the engine in the browser.
            </p>
        </div>
    )
}
