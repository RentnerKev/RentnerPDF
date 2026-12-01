// Snippets of docs/usage.md: scripts, directions, fallback, emoji and
// variable fonts.
// #region fonts
import { readFile } from 'node:fs/promises'
import { createEngine, Document, Page, Text, View } from '@rentnerkev/pdf'

// Text falls back per character: the font-family stack, the default family
// (the first registered font's), every registered font in this order, then
// the bundled Noto Sans. Emoji prefer color fonts.
const engine = await createEngine({
    fonts: [
        await readFile('fonts/NotoSansHebrew-Regular.ttf'),
        await readFile('fonts/NotoColorEmoji.ttf'), // COLR or CBDT
        await readFile('fonts/OpenSans-Variable.ttf'), // one file, every weight
    ],
})
// #endregion fonts

// #region direction
const invoice = (
    <Document lang="he" dir="rtl">
        <Page className="p-page">
            {/* text-start is the right edge, flex rows run right to left */}
            <Text className="text-start text-lg font-bold">חשבונית 2026</Text>
            <View className="flex flex-row justify-between border-b ps-4">
                <Text>סה״כ</Text>
                <Text>₪ 1,234.00</Text>
            </View>
            <Text dir="ltr" lang="en">
                Reference: INV-2026-0042 🎉
            </Text>
        </Page>
    </Document>
)
// #endregion direction

// #region variable
const weights = (
    <View className="font-['Open_Sans']">
        <Text className="font-light">Light</Text>
        <Text className="font-semibold font-stretch-condensed">
            SemiBold Condensed
        </Text>
        <Text style={{ fontVariationSettings: "'wght' 650" }}>Settings</Text>
    </View>
)
// #endregion variable

const result = await engine.renderDetailed(invoice)
const variableResult = await engine.renderDetailed(
    <Document>
        <Page className="p-page">{weights}</Page>
    </Document>,
)

export { result, variableResult }
