// White space in plain and inline text, as a Markdown export renders it:
// line feeds that start new lines in a default Text, line feeds that
// collapse into spaces, an indented preformatted block with a tab, a
// pre-wrap paragraph that wraps, labels kept on one line in a narrow column,
// and a Markdown paragraph whose inline code keeps its spaces while a long
// link wraps around it.
import { Document, Link, Page, Text, View } from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const code = 'whitespace-pre-wrap bg-slate-100 text-[8pt] text-rose-800'
const link = 'text-blue-700 underline'

function Detail({
    label,
    value,
}: {
    label: string
    value: string
}): PdfElement {
    return (
        <View className="flex flex-row gap-1">
            <Text className="font-bold whitespace-nowrap">{label}</Text>
            <Text>{value}</Text>
        </View>
    )
}

export function WhiteSpace(): PdfElement {
    return (
        <Document
            title="Release notes"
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
                    Release notes
                </Text>
                <View className="mt-2 flex flex-row gap-4">
                    <Text>
                        {'Muster GmbH\nMusterstraße 1\n12345 Musterstadt'}
                    </Text>
                    <Text className="flex-1 whitespace-normal text-slate-500">
                        {'These line feeds\ncollapse into spaces,\nas in HTML.'}
                    </Text>
                </View>
                <View className="mt-2 flex flex-row gap-3">
                    <Text className="w-[36mm]">
                        To publish, run{' '}
                        <Text role="code" className={code}>
                            {'git  tag  -s  v1.2.1'}
                        </Text>{' '}
                        and{' '}
                        <Text role="code" className={code}>
                            {'git  push  --tags'}
                        </Text>
                        . Read the{' '}
                        <Link
                            src="https://example.com/docs/release-tagging"
                            className={link}
                        >
                            release tagging guide for maintainers of this
                            project
                        </Link>{' '}
                        before{' '}
                        <Text className="whitespace-nowrap">v1.2.1 ships</Text>.
                    </Text>
                    <View className="flex-1 flex flex-col gap-1 border-l border-slate-300 pl-3">
                        <Detail label="Release date:" value="9 December 2026" />
                        <Detail
                            label="Support until:"
                            value="the next minor release"
                        />
                        <Detail
                            label="Checksum (SHA-256):"
                            value="see the release page"
                        />
                    </View>
                </View>
                <Text className="mt-2 bg-slate-100 p-1 text-[8pt] whitespace-pre">
                    {
                        'release:\n  tag: v1.2.1\n  notes:\n\t- inline runs\n\t- white space modes'
                    }
                </Text>
                <Text className="mt-2 w-[50mm] whitespace-pre-wrap">
                    {
                        '  Indented by two spaces, this paragraph keeps  double  spaces and still wraps at the edge of its box.'
                    }
                </Text>
            </Page>
        </Document>
    )
}
