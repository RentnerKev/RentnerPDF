// Links, anchors and the outline over several pages: a contents list of
// internal links, external links (https, mailto, tel), headings that become
// nested bookmarks, an explicit bookmark on a figure, a heading kept out of
// the outline, an `Anchor`, and a link box split across a page break.
import {
    Anchor,
    Document,
    Link,
    Page,
    Svg,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

const chapters = [
    { id: 'scope', title: 'Scope of services', paragraphs: 5 },
    { id: 'terms', title: 'Terms of payment', paragraphs: 7 },
    { id: 'liability', title: 'Liability', paragraphs: 9 },
] as const

function paragraph(chapter: string, index: number): string {
    return `${chapter}, paragraph ${index}. This placeholder text stands in for the clauses of a framework agreement; its only purpose is to fill the page so that chapters start on later pages and the links have somewhere to jump to.`
}

export function Navigation(): PdfElement {
    return (
        <Document
            title="Framework agreement"
            author="Muster GmbH"
            creator="RentnerPDF corpus"
            creationDate="2026-12-01T09:00:00+01:00"
            lang="en"
        >
            <Page size="A5" className="p-[15mm] text-[9pt] leading-snug">
                <Text role="h1" className="text-base font-bold">
                    Framework agreement
                </Text>
                <Text
                    role="h2"
                    id="top-of-contents"
                    bookmark={false}
                    className="mt-3 font-bold"
                >
                    Contents
                </Text>
                <View className="mt-1 flex flex-col gap-1">
                    {chapters.map(({ id, title }, index) => (
                        <Link
                            key={id}
                            href={`#${id}`}
                            className="flex flex-row justify-between text-teal-800 underline"
                        >
                            <Text>{`${index + 1}  ${title}`}</Text>
                        </Link>
                    ))}
                    <Link href="#appendix" className="text-teal-800 underline">
                        <Text>Appendix: signature</Text>
                    </Link>
                </View>
                <View className="mt-3 flex flex-row gap-3 text-[8pt]">
                    <Link href="https://example.com/agreement">
                        <Text className="text-blue-700 underline">
                            example.com/agreement
                        </Text>
                    </Link>
                    <Link href="mailto:office@example.com">
                        <Text className="text-blue-700 underline">
                            office@example.com
                        </Text>
                    </Link>
                    <Link href="tel:+49000000000">
                        <Text className="text-blue-700 underline">
                            +49 000 000000
                        </Text>
                    </Link>
                </View>
                {chapters.map(({ id, title, paragraphs }, chapter) => (
                    <View key={id} className="mt-4 flex flex-col gap-2">
                        <Text
                            role="h2"
                            id={id}
                            className="text-sm font-bold text-teal-900"
                        >
                            {`${chapter + 1} ${title}`}
                        </Text>
                        {Array.from({ length: paragraphs }, (_, index) => (
                            <Text key={index} role="p">
                                {paragraph(title, index + 1)}
                            </Text>
                        ))}
                        <Text role="h3" className="font-bold">
                            {`${chapter + 1}.1 Details`}
                        </Text>
                        <Link
                            href="#top-of-contents"
                            className="border border-teal-700 p-1"
                        >
                            <Text className="text-[8pt] text-teal-800">
                                Back to the contents
                            </Text>
                        </Link>
                    </View>
                ))}
                <Link
                    href="https://example.com/agreement/full-text"
                    className="mt-4 bg-teal-50 p-2"
                >
                    {Array.from({ length: 12 }, (_, index) => (
                        <Text key={index}>
                            {`Long linked box, part ${index + 1}: the whole box links to the full text and continues on the next page when it does not fit.`}
                        </Text>
                    ))}
                </Link>
                <Anchor id="appendix" bookmark="Appendix" />
                <View className="mt-4 flex flex-row items-center gap-3">
                    <Svg
                        src={corpusImage('images/seal.svg')}
                        alt="Signature seal"
                        className="w-16"
                        bookmark={{ title: 'Signature seal', level: 2 }}
                    />
                    <Text>Signed for Muster GmbH, Musterstadt</Text>
                </View>
            </Page>
        </Document>
    )
}
