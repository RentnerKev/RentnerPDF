/** @jsxImportSource @rentnerkev/pdf */
import { Document, Page, Text, View } from '@rentnerkev/pdf'

export default (
    <Document
        title="Workshop registration"
        lang="en"
        formFields={[
            {
                type: 'text',
                name: 'participant',
                label: 'Participant name',
                page: 1,
                rect: { x: 40, y: 158, width: 390, height: 28 },
            },
            {
                type: 'text',
                name: 'team',
                label: 'Team',
                page: 1,
                rect: { x: 40, y: 222, width: 390, height: 28 },
            },
            {
                type: 'checkbox',
                name: 'materials',
                label: 'Include printed materials',
                page: 1,
                rect: { x: 40, y: 278, width: 18, height: 18 },
            },
        ]}
    >
        <Page
            size="A4"
            className="p-[40pt] text-[11pt] leading-[16pt] text-slate-800"
        >
            <View className="h-[96pt]">
                <Text className="mb-[8pt] text-[10pt] font-bold text-teal-700">
                    FIELD NOTES / DESIGN WORKSHOP
                </Text>
                <Text
                    role="h1"
                    className="text-[22pt] font-bold leading-[30pt]"
                >
                    Workshop registration
                </Text>
                <Text className="text-slate-600">
                    Thursday, 9 April · Studio 3 · 10 am to 4 pm
                </Text>
            </View>
            <View className="h-[64pt]">
                <Text className="font-bold">Participant name</Text>
            </View>
            <View className="h-[64pt]">
                <Text className="font-bold">Team</Text>
            </View>
            <Text className="pl-[26pt] pt-[15pt]">
                Include printed materials
            </Text>
        </Page>
    </Document>
)
