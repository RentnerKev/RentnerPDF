import { writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import {
    createEngine,
    Document,
    Page,
    Svg,
    Text,
    View,
} from '../web/src/index.ts'

// Writes fixtures/pdf/letterhead.pdf: a DIN A4 stationery page (brand band,
// logo, sender line, fold and punch marks, footer with placeholder company
// data) that the letterhead tests and corpus documents draw behind their
// content. It is rendered once with RentnerPDF and committed; run
// `bun scripts/generate-letterhead.tsx` after `bun run build:native` only to
// change it deliberately, then refresh the snapshot and visual baselines.

const logo = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48">
  <circle cx="24" cy="24" r="22" fill="#0f766e"/>
  <path d="M14 30 L24 14 L34 30 Z" fill="#ccfbf1"/>
  <circle cx="24" cy="31" r="4" fill="#ccfbf1"/>
</svg>`

/** A fold or punch mark at the left edge; classes give its position. */
function Mark({ className }: { className: string }) {
    return (
        <View
            className={`absolute left-[4mm] h-[0.3pt] bg-gray-400 ${className}`}
        />
    )
}

function Letterhead() {
    return (
        <Document title="Letterhead" creator="RentnerPDF fixtures">
            <Page size="A4">
                <View className="h-[12mm] bg-teal-700" />
                <View className="absolute top-[18mm] right-[20mm] flex flex-row items-center gap-3">
                    <Text className="text-right text-[9pt] leading-tight text-gray-600">
                        {'Muster GmbH\nBeispielstraße 1\n12345 Musterstadt'}
                    </Text>
                    <Svg src={logo} className="w-[14mm]" alt="Muster GmbH" />
                </View>
                <Mark className="top-[105mm] w-[5mm]" />
                <Mark className="top-[148.5mm] w-[7mm]" />
                <Mark className="top-[210mm] w-[5mm]" />
                <View className="absolute bottom-[10mm] left-[25mm] right-[20mm] flex flex-row justify-between border-t border-teal-700 pt-2 text-[7pt] text-gray-600">
                    <Text>
                        {
                            'Muster GmbH · Geschäftsführung: N. N.\nAmtsgericht Musterstadt HRB 00000'
                        }
                    </Text>
                    <Text>
                        {'Beispielbank\nIBAN DE00 0000 0000 0000 0000 00'}
                    </Text>
                    <Text>{'info@example.com\nwww.example.com'}</Text>
                </View>
            </Page>
        </Document>
    )
}

const engine = await createEngine({ backend: 'native' })
const pdf = await engine.render(<Letterhead />)
const target = fileURLToPath(
    new URL('../fixtures/pdf/letterhead.pdf', import.meta.url),
)
writeFileSync(target, pdf)
console.log(`Wrote ${pdf.length} bytes to fixtures/pdf/letterhead.pdf`)
