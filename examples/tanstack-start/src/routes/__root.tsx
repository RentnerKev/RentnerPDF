import {
    HeadContent,
    Link,
    Scripts,
    createRootRoute,
} from '@tanstack/react-router'
import type { ReactNode } from 'react'
import appCss from '../styles.css?url'

export const Route = createRootRoute({
    head: () => ({
        meta: [
            { charSet: 'utf-8' },
            {
                name: 'viewport',
                content: 'width=device-width, initial-scale=1',
            },
            { title: 'RentnerPDF with TanStack Start' },
        ],
        links: [{ rel: 'stylesheet', href: appCss }],
    }),
    shellComponent: RootDocument,
})

function RootDocument({ children }: { children: ReactNode }) {
    return (
        <html lang="en">
            <head>
                <HeadContent />
            </head>
            <body className="flex h-dvh flex-col bg-white text-gray-900">
                <nav className="flex gap-6 border-b border-gray-200 px-6 py-3 text-sm">
                    <Link to="/viewer">PDF viewer</Link>
                    <Link to="/editor">Live preview</Link>
                    <Link to="/editor/local">Local preview</Link>
                    <Link to="/e-invoice">E-invoice</Link>
                    <Link to="/xrechnung">XRechnung</Link>
                </nav>
                <main className="min-h-0 flex-1">{children}</main>
                <Scripts />
            </body>
        </html>
    )
}
