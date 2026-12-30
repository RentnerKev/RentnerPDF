// Snippets of docs/usage.md: className, style, line breaking and themes.
// #region classname
import { clsx } from 'clsx'
import { Document, Page, Text, View } from '@rentnerkev/pdf'

function Badge({ overdue }: { overdue: boolean }) {
    return (
        <Text
            className={clsx(
                'rounded px-2 py-0.5 text-xs font-semibold',
                overdue
                    ? 'bg-red-100 text-red-700'
                    : 'bg-teal-50 text-teal-700',
            )}
        >
            {overdue ? 'Overdue' : 'Open'}
        </Text>
    )
}
// #endregion classname

// #region style
const box = (
    <View
        className="border border-gray-300 p-4"
        style={{
            paddingTop: 24,
            width: '80mm',
            backgroundColor: 'oklch(97% 0.01 180)',
        }}
    >
        <Text style={{ fontSize: 9, lineHeight: 1.4 }}>
            Numbers are points.
        </Text>
    </View>
)
// #endregion style

// #region space-divide
const services = (
    <View className="divide-y divide-gray-300">
        {['Setup', 'Maintenance', 'Backup'].map((name) => (
            <View key={name} className="space-y-1 py-2">
                <Text className="font-bold">{name}</Text>
                <Text>Price per month, plus VAT</Text>
            </View>
        ))}
    </View>
)
// #endregion space-divide

// #region decorations
const corrected = (
    <Text>
        The <Text className="line-through decoration-2">old</Text> price is{' '}
        <Text className="underline decoration-double underline-offset-2">
            240.00 EUR
        </Text>
        .
    </Text>
)
// #endregion decorations

// #region alignment
const signatures = (
    <View className="grid h-[30mm] grid-cols-2 place-items-center">
        <Text>Customer</Text>
        <Text className="justify-self-end">Contractor</Text>
    </View>
)
// #endregion alignment

// #region baseline
const price = (
    <View className="flex items-baseline gap-[1mm]">
        <Text>from</Text>
        <Text className="text-3xl font-bold">480</Text>
        <Text className="text-xs">EUR per month</Text>
    </View>
)
// #endregion baseline

// #region invisible
function Exercise({ solved }: { solved: boolean }) {
    return (
        <Text>
            Seven times eight is{' '}
            <Text className={solved ? undefined : 'invisible'}>56</Text>.
        </Text>
    )
}
// #endregion invisible

// #region opacity
const archived = (
    <View className="border border-gray-300 bg-white p-4 opacity-50">
        <Text>The box, its border and its text fade together.</Text>
    </View>
)
// #endregion opacity

// #region gradients
const banner = (
    <View className="rounded-lg bg-linear-to-r from-teal-700 to-sky-500 p-4">
        <Text className="font-bold text-white">Annual report</Text>
    </View>
)
// #endregion gradients

// #region backgrounds
import { readFile } from 'node:fs/promises'

const photo = await readFile('cover.jpg')
const dots = `<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12">
    <circle cx="6" cy="6" r="1" fill="#cbd5e1" />
</svg>`

const cover = (
    <View background={dots} className="p-6">
        <View
            background={photo}
            className="flex h-48 justify-end rounded-lg bg-cover bg-center p-4"
        >
            <Text className="text-xl font-bold text-white">Our year</Text>
        </View>
    </View>
)
// #endregion backgrounds

// #region shadows
const card = (
    <View className="rounded-lg bg-white p-4 shadow-md ring-1 ring-black/10">
        <Text>Open amount: 1,240.00 EUR</Text>
    </View>
)
// #endregion shadows

// #region transforms
const stamped = (
    <View className="relative border border-gray-300 p-4">
        <Text>Quote 2026-014</Text>
        <Text className="absolute top-3 right-4 -rotate-12 text-xl font-bold text-red-700">
            Draft
        </Text>
    </View>
)
// #endregion transforms

// #region variants
const rows = ['Consulting', 'Travel', 'Hosting'].map((name) => (
    <Text key={name} className="px-2 py-1 odd:bg-gray-50 last:border-b">
        {name}
    </Text>
))
// #endregion variants

// #region word-breaking
const contact = (
    <View className="w-[96pt]">
        <Text className="wrap-anywhere">
            https://example.com/averylongpathwithoutanyseparators
        </Text>
        <Text style={{ overflowWrap: 'break-word' }}>
            averylongmailboxwithoutseparators@example.com
        </Text>
    </View>
)
// #endregion word-breaking

// #region white-space
const releaseNote = (
    <View className="flex w-[140pt] flex-col gap-1">
        <Text>{'Muster GmbH\nMusterstraße 1\n12345 Musterstadt'}</Text>
        <Text>
            Run{' '}
            <Text role="code" className="bg-slate-100 whitespace-pre-wrap">
                {'git  push  --tags'}
            </Text>{' '}
            before <Text className="whitespace-nowrap">v1.2.1 ships</Text>.
        </Text>
        <Text className="text-xs whitespace-pre">
            {'release:\n  tag: v1.2.1\n\t- white space modes'}
        </Text>
    </View>
)
// #endregion white-space

// #region truncated-text
import { Cell, Link, Row, Table } from '@rentnerkev/pdf'

const product =
    'Stainless steel hexagon head screw with washer, M8 × 40 mm, pack of 100'

const labels = (
    <View className="flex w-[90mm] flex-col gap-2 text-sm">
        <Table
            columns={[
                { width: '20mm' },
                { width: '40mm' },
                { width: '1fr', align: 'right' },
            ]}
            cellClassName="px-2 py-1"
        >
            <Row className="border-b">
                <Cell>4711</Cell>
                <Cell className="truncate">{product}</Cell>
                <Cell>12.90 €</Cell>
            </Row>
            <Row className="border-b">
                <Cell>4712</Cell>
                <Cell className="line-clamp-2">{product}</Cell>
                <Cell>13.90 €</Cell>
            </Row>
        </Table>
        <Text className="truncate">
            See <Link href="https://example.com/4711">{product}</Link>
        </Text>
    </View>
)
// #endregion truncated-text

// #region line-breaking
const terms = (
    <View lang="de-DE" className="flex flex-col gap-2 text-sm">
        <Text className="hyphens-auto text-justify">
            Die Zahlungserinnerung betrifft Rechnungsbeträge aus Lieferungen und
            Leistungen des Abrechnungszeitraums.
        </Text>
        <Text lang="en-GB" className="hyphens-auto text-pretty">
            English text in the same document uses the English patterns.
        </Text>
        <Text className="text-xl font-bold text-balance">
            Bericht über die Prüfung des Jahresabschlusses
        </Text>
        <Text>{'Soft hyphens break here: Liefer\u00ADbedingungen'}</Text>
    </View>
)
// #endregion line-breaking

// #region hyphenation
const letter = (
    <Document
        lang="de"
        hyphenation={{
            minWord: 8,
            minBefore: 3,
            minAfter: 3,
            exceptions: ['Haus\u00ADverwaltungs\u00ADbeirat', 'RentnerPDF'],
        }}
    >
        <Page>
            <Text className="hyphens-auto">
                Der Hausverwaltungsbeirat druckt mit RentnerPDF.
            </Text>
        </Page>
    </Document>
)
// #endregion hyphenation

// #region theme
import { createEngine, themeFromCss } from '@rentnerkev/pdf'

const engine = await createEngine({
    theme: [
        themeFromCss(`
            @theme { --color-brand: #0f766e; --font-display: 'Noto Sans'; }
            .rentner-pdf { --color-brand: #115e59; }
        `),
        { '--spacing-page': '25mm' }, // JS overrides, applied last
    ],
    rootFontSize: 16,
})
const themeWarnings = engine.themeWarnings // INVALID_THEME warnings; [] when sound
// #endregion theme

// #region theme-file
import { themeFromCssFile } from '@rentnerkev/pdf/node'

const appEngine = await createEngine({
    // Follows relative and @rentnerkev/* imports; tailwindcss is built in.
    theme: await themeFromCssFile('src/styles.css'),
})
// #endregion theme-file

// #region tailwind-merge
import { extendTailwindMerge } from 'tailwind-merge'
import {
    rentnerPdfMergeConfig,
    type RentnerPdfClassGroupId,
} from '@rentnerkev/pdf'

// twMerge that also knows the print utilities: 'widows-2 widows-3' → 'widows-3'
export const twMerge = extendTailwindMerge<RentnerPdfClassGroupId>(
    rentnerPdfMergeConfig,
)
// #endregion tailwind-merge

const result = await engine.renderDetailed(
    <Document>
        <Page className="p-page">
            <Text className="font-display text-brand">Brand colors</Text>
            <Badge overdue />
            {box}
            {services}
            {corrected}
            {signatures}
            {price}
            <Exercise solved={false} />
            {archived}
            {banner}
            {cover}
            {card}
            {stamped}
            {rows}
            {contact}
            {releaseNote}
            {labels}
            {terms}
        </Page>
    </Document>,
)
const appResult = await appEngine.renderDetailed(
    <Document>
        <Page className="p-page">
            <Text className="text-brand">App tokens</Text>
        </Page>
    </Document>,
)

const letterResult = await engine.renderDetailed(letter)

export { appEngine, appResult, letterResult, result, themeWarnings }
