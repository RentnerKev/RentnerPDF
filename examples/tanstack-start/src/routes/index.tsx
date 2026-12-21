import { Link, createFileRoute } from '@tanstack/react-router'

function Home() {
    return (
        <div className="max-w-prose space-y-4 p-6">
            <h1 className="text-2xl font-bold">
                RentnerPDF with TanStack Start
            </h1>
            <p>
                <Link to="/viewer" className="underline">
                    PDF viewer
                </Link>{' '}
                opens an existing PDF.
            </p>
            <p>
                <Link to="/editor" className="underline">
                    Live preview
                </Link>{' '}
                shows the pages of an invoice while you edit it. The server lays
                them out.
            </p>
            <p>
                <Link to="/editor/local" className="underline">
                    Local preview
                </Link>{' '}
                is the same editor with the engine in the browser.
            </p>
            <p>
                <Link to="/e-invoice" className="underline">
                    E-invoice
                </Link>{' '}
                opens a Factur-X PDF with its invoice data, checked against the
                pages and the rules of EN 16931.
            </p>
            <p>
                <Link to="/xrechnung" className="underline">
                    XRechnung
                </Link>{' '}
                shows an invoice that arrives as XML, without a PDF.
            </p>
        </div>
    )
}

export const Route = createFileRoute('/')({ component: Home })
