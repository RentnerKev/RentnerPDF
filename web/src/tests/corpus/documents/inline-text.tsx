// Inline runs in wrapping paragraphs, as a Markdown policy renders them:
// bold, italic and code runs with a background, underlined links that wrap
// over a line and a page break, an internal link, nested runs with their own
// language, size, case and letter spacing, a struck-through run, a page
// number inside a run, a justified paragraph, a Hebrew phrase inside a link
// and the tagged Strong, Em, Code and Link elements of every paragraph.
import {
    Document,
    Link,
    Page,
    PageNumber,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.ts'

const code = 'bg-slate-100 text-[8pt] text-rose-800'
const link = 'text-blue-700 underline'

function Item({ children }: { children?: PdfNode }): PdfElement {
    return (
        <View role="listitem" className="flex flex-row gap-2">
            <Text role="label">•</Text>
            <Text className="flex-1">{children}</Text>
        </View>
    )
}

const clause = (index: number): string =>
    `Clause ${index}. This placeholder text stands in for the body of a privacy policy; it only fills the page, so that the paragraph with the long link starts near its bottom.`

export function InlineText(): PdfElement {
    return (
        <Document
            title="Privacy policy"
            author="Muster GmbH"
            creator="RentnerPDF corpus"
            creationDate="2026-12-01T09:00:00+01:00"
            lang="en"
            tagged
        >
            <Page
                size={{ width: 298, height: 420 }}
                className="p-[10mm] text-[9pt] leading-snug"
            >
                <Text role="h1" className="text-base font-bold">
                    Privacy policy
                </Text>
                <Text className="mt-2">
                    Please review our{' '}
                    <Text role="strong" className="font-bold">
                        Privacy Policy
                    </Text>{' '}
                    or contact{' '}
                    <Link src="mailto:privacy@example.com" className={link}>
                        privacy@example.com
                    </Link>{' '}
                    and pass the{' '}
                    <Text role="code" className={code}>
                        --export
                    </Text>{' '}
                    flag.
                </Text>
                <Text className="mt-2 text-justify">
                    We keep your data{' '}
                    <Text role="em" className="italic">
                        only as long as needed
                    </Text>{' '}
                    and delete it after{' '}
                    <Text className="text-[13pt] font-bold text-teal-800">
                        30 days
                    </Text>
                    . Requests in German are welcome:{' '}
                    <Text lang="de" className="italic">
                        Auskunft nach Art. 15 DSGVO
                    </Text>
                    . This sentence is{' '}
                    <Text className="text-slate-500 line-through">
                        no longer
                    </Text>{' '}
                    part of the policy, and{' '}
                    <Text className="uppercase tracking-wide">
                        defined terms
                    </Text>{' '}
                    stand out.
                </Text>
                <View role="list" className="mt-2 flex flex-col gap-1">
                    <Item>
                        <Text role="strong" className="font-bold">
                            Access:
                        </Text>{' '}
                        read the{' '}
                        <Link href="#rights" className={link}>
                            section on your{' '}
                            <Text role="em" className="italic">
                                rights
                            </Text>
                        </Link>
                        .
                    </Item>
                    <Item>
                        <Text role="strong" className="font-bold">
                            Hebrew:
                        </Text>{' '}
                        <Link href="https://example.com/he" className={link}>
                            the summary <Text lang="he">פרטיות ומידע</Text> in
                            Hebrew
                        </Link>
                        .
                    </Item>
                </View>
                {Array.from({ length: 4 }, (_, index) => (
                    <Text key={index} className="mt-2">
                        {clause(index + 1)}
                    </Text>
                ))}
                <Text className="mt-2">
                    The full text is available as{' '}
                    <Link
                        src="https://example.com/privacy/full-text"
                        className={link}
                    >
                        the archived full text of this policy with all annexes,
                        the history of its changes and the contact details of
                        the data protection officer in every country
                    </Link>
                    , linked over several lines and a page break. Older
                    versions stay available on request.
                </Text>
                <Text role="h2" id="rights" className="mt-3 text-sm font-bold">
                    Your rights
                </Text>
                <Text className="mt-1">
                    You read this on page{' '}
                    <Text role="strong" className="font-bold">
                        <PageNumber />
                    </Text>
                    . Call{' '}
                    <Link href="tel:+49000000000" className={link}>
                        +49 000 000000
                    </Link>{' '}
                    for anything else.
                </Text>
            </Page>
        </Document>
    )
}
