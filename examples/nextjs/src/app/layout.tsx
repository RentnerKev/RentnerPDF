import type { Metadata } from 'next'
import Link from 'next/link'
import type { ReactNode } from 'react'
import './globals.css'

export const metadata: Metadata = { title: 'RentnerPDF with Next.js' }

export default function RootLayout({ children }: { children: ReactNode }) {
    return (
        <html lang="en">
            <body className="flex h-dvh flex-col bg-white text-gray-900">
                <nav className="flex gap-6 border-b border-gray-200 px-6 py-3 text-sm">
                    <Link href="/viewer">PDF viewer</Link>
                    <Link href="/editor">Live preview</Link>
                    <Link href="/editor/local">Local preview</Link>
                    <Link href="/e-invoice">E-invoice</Link>
                    <Link href="/xrechnung">XRechnung</Link>
                </nav>
                <main className="min-h-0 flex-1">{children}</main>
            </body>
        </html>
    )
}
