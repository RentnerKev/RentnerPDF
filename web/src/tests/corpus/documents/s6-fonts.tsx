// S6 typography corpus, fonts: per-character fallback through the
// registered fonts, CSS font-family stacks, color emoji (COLRv1) with skin
// tones, joiner, flag, keycap and variation selector sequences as single
// clusters, and one variable font file (Open Sans) at several weights and
// widths, with an explicit font-variation-settings.
import { Document, Page, Text, View } from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'

function Section({
    title,
    children,
}: {
    title: string
    children?: PdfNode
}): PdfElement {
    return (
        <View role="section" className="mt-4 flex flex-col gap-1">
            <Text
                role="h2"
                className="border-b border-gray-300 pb-0.5 text-xs font-bold text-gray-500"
            >
                {title}
            </Text>
            {children}
        </View>
    )
}

const weights = [
    ['font-light', 'Light 300'],
    ['font-normal', 'Regular 400'],
    ['font-medium', 'Medium 500'],
    ['font-semibold', 'SemiBold 600'],
    ['font-bold', 'Bold 700'],
    ['font-extrabold', 'ExtraBold 800'],
] as const

export function S6Fonts(): PdfElement {
    return (
        <Document title="S6 fonts" lang="en">
            <Page size="A4" className="p-[15mm] text-sm text-gray-900">
                <Text role="h1" className="text-3xl leading-tight font-bold">
                    Fonts
                </Text>

                <Section title="Fallback per character">
                    <Text className="text-base">
                        Latin, Ελληνικά, Кириллица, العربية, עברית, हिन्दी, ไทย,
                        中文 and 😀 in one paragraph.
                    </Text>
                </Section>

                <Section title="Font family stacks">
                    <Text className="font-['Open_Sans',sans-serif] text-base">
                        Open Sans Regular 400 – Noto Sans fills in: fjqkyz
                    </Text>
                    <Text className="font-['Unknown_Family',serif] text-base">
                        An unknown family falls back to the default family.
                    </Text>
                </Section>

                <Section title="Color emoji">
                    <Text className="text-xl">
                        😀 👍🏽 👩‍💻 👨‍👩‍👧‍👦 🇩🇪 1️⃣ ❤️ 🎉 🚀 ✅
                    </Text>
                    <Text dir="rtl" lang="he" className="text-base">
                        שלום 🎉 עולם
                    </Text>
                </Section>

                <Section title="One variable font, many instances">
                    <View className="flex flex-row flex-wrap gap-x-4 gap-y-1 font-['Open_Sans'] text-lg">
                        {weights.map(([weight, label]) => (
                            <Text key={weight} className={weight}>
                                {label}
                            </Text>
                        ))}
                    </View>
                    <View className="flex flex-row gap-x-4 font-['Open_Sans'] text-lg">
                        <Text className="font-stretch-condensed">
                            Condensed
                        </Text>
                        <Text className="font-bold font-stretch-[87.5%]">
                            Bold Condensed
                        </Text>
                        <Text className="[font-variation-settings:'wght'_650]">
                            Settings: wght 650
                        </Text>
                        <Text
                            style={{
                                fontStretch: 'condensed',
                                fontVariationSettings: "'wght' 350",
                            }}
                        >
                            Light Condensed
                        </Text>
                    </View>
                </Section>
            </Page>
        </Document>
    )
}
