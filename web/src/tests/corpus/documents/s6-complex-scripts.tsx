// S6 typography corpus, complex scripts: Arabic joining with vowel marks,
// Hebrew points, Devanagari conjuncts, reph and the reordered i-matra, Thai
// broken between dictionary words in a narrow column, and Chinese broken
// between ideographs but never before closing punctuation. Each sample
// carries its `lang`, which the shaper receives with the run's script.
import { Document, Page, Text, View } from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'

function Sample({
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

export function S6ComplexScripts(): PdfElement {
    return (
        <Document title="S6 complex scripts" lang="en">
            <Page size="A4" className="p-[15mm] text-sm text-gray-900">
                <Text role="h1" className="text-3xl leading-tight font-bold">
                    Complex scripts
                </Text>

                <Sample title="Arabic with vowel marks">
                    <Text dir="rtl" lang="ar" className="text-xl">
                        مَرْحَبًا بِكُمْ فِي الْمَكْتَبَةِ الْجَدِيدَةِ
                    </Text>
                </Sample>

                <Sample title="Hebrew with points">
                    <Text dir="rtl" lang="he" className="text-xl">
                        שָׁלוֹם עוֹלָם
                    </Text>
                </Sample>

                <Sample title="Devanagari">
                    <Text lang="hi" className="text-base">
                        नमस्ते दुनिया। हिन्दी में संयुक्ताक्षर क्ष, त्र, ज्ञ और
                        श्र जुड़ते हैं; इ की मात्रा कि और लि में व्यंजन से पहले
                        लिखी जाती है। धर्म और कार्य में रेफ़ दिखता है।
                    </Text>
                </Sample>

                <Sample title="Thai in a narrow column">
                    <Text lang="th" className="w-[42mm] bg-gray-50 text-base">
                        ภาษาไทยไม่มีการเว้นวรรคระหว่างคำแต่ตัดบรรทัดตามพจนานุกรมได้ถูกต้อง
                        สวัสดีครับยินดีต้อนรับ
                    </Text>
                </Sample>

                <Sample title="Chinese in a narrow column">
                    <Text
                        lang="zh-CN"
                        className="w-[40mm] bg-gray-50 text-base"
                    >
                        汉字排版：中文没有空格，每个字之间都可以换行，但标点符号不能出现在行首。简体中文支持测试文档。
                    </Text>
                </Sample>
            </Page>
        </Document>
    )
}
