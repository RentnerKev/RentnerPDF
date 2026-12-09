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
            {rows}
            {contact}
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

export { appEngine, appResult, result, themeWarnings }
