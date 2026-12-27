/** @jsxImportSource react */
// Snippets of docs/migrating-from-react-pdf.md: one RentnerPDF example per
// React-PDF concept. Placeholder data only.
const longText = 'Placeholder text. '.repeat(200)

// #region styles
import type { ReactNode } from 'react'
import { clsx } from 'clsx'
import { Text, View } from '@rentnerkev/pdf/react'

function Row({ zebra, children }: { zebra: boolean; children: ReactNode }) {
    return (
        <View className={clsx('flex py-[3pt]', zebra && 'bg-gray-100')}>
            {children}
        </View>
    )
}

const header = (
    <View className="mb-[28pt] flex justify-between">
        <Text className="font-bold">Muster GmbH</Text>
        <Text style={{ fontSize: 7, color: '#6b7280' }}>Invoice 2026-001</Text>
    </View>
)
// #endregion styles

// #region fonts
import { readFile } from 'node:fs/promises'
import { createEngine } from '@rentnerkev/pdf'

// One engine per process; the first font's family is the default family.
const engine = await createEngine({
    fonts: [
        await readFile('fonts/Brand-Regular.ttf'),
        await readFile('fonts/Brand-Bold.ttf'), // font-bold picks it
    ],
})
// #endregion fonts

// #region page-numbers
import {
    Footer,
    Header,
    Page,
    PageNumber,
    TotalPages,
} from '@rentnerkev/pdf/react'

const page = (
    <Page size="A4" className="px-[57pt] pt-[42pt] pb-[28pt] text-[9pt]">
        <Header className="text-right text-[7pt]">
            <Text>Muster GmbH</Text>
        </Header>
        {header}
        <Row zebra={false}>
            <Text>First row</Text>
        </Row>
        <Row zebra>
            <Text>Second row</Text>
        </Row>
        <Footer className="text-center text-[7pt]">
            <Text>
                Page <PageNumber /> of <TotalPages />
            </Text>
        </Footer>
    </Page>
)
// #endregion page-numbers

// #region breaks
import { Keep, PageBreak } from '@rentnerkev/pdf/react'

const flow = (
    <Page size="A4" className="p-page">
        <Text>{longText}</Text>
        {/* break → a page break before the next element */}
        <PageBreak />
        {/* minPresenceAhead → keep a heading with what follows */}
        <Text className="keep-with-next text-lg font-bold">Terms</Text>
        {/* wrap={false} → keep the block on one page */}
        <Keep>
            <Text>Payable within 14 days.</Text>
            <Text>Muster GmbH · Musterstraße 1 · 12345 Musterstadt</Text>
        </Keep>
        {/* orphans / widows props → classes */}
        <Text className="orphans-3 widows-3">{longText}</Text>
    </Page>
)
// #endregion breaks

// #region render
import { writeFile } from 'node:fs/promises'
import { Document, renderToPdf } from '@rentnerkev/pdf/react'

const doc = (
    <Document title="Invoice 2026-001">
        {page}
        {flow}
    </Document>
)

// renderToBuffer → a Uint8Array
const pdf = await renderToPdf(doc, { engine })

// renderToFile → write the bytes yourself
await writeFile('invoice-2026-001.pdf', pdf)

// renderToStream / pdf().toBlob() → wrap the bytes
const response = new Response(pdf, {
    headers: { 'content-type': 'application/pdf' },
})
const blob = new Blob([pdf], { type: 'application/pdf' })
// #endregion render

export { blob, pdf, response }
