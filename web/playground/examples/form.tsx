/** @jsxImportSource @rentnerkev/pdf */
import {
    ButtonField,
    CheckboxField,
    Document,
    Page,
    RadioField,
    SelectField,
    Text,
    TextField,
    View,
} from '@rentnerkev/pdf'

const sessions = ['Typography', 'Color', 'Print production']

export default (
    <Document title="Workshop registration" lang="en">
        <Page
            size="A4"
            className="p-[40pt] text-[11pt] leading-[16pt] text-slate-800"
        >
            <Text className="mb-[8pt] text-[10pt] font-bold text-teal-700">
                FIELD NOTES / DESIGN WORKSHOP
            </Text>
            <Text role="h1" className="text-[22pt] leading-[30pt] font-bold">
                Workshop registration
            </Text>
            <Text className="text-slate-600">
                Thursday, 9 April · Studio 3 · 10 am to 4 pm
            </Text>
            <View className="mt-[24pt] grid grid-cols-2 gap-[16pt]">
                <View className="flex flex-col gap-[4pt]">
                    <Text className="font-bold">Participant name</Text>
                    <TextField
                        name="participant"
                        label="Participant name"
                        required
                        className="rounded bg-slate-50"
                    />
                </View>
                <View className="flex flex-col gap-[4pt]">
                    <Text className="font-bold">Session</Text>
                    <SelectField
                        name="session"
                        label="Session"
                        options={sessions}
                        value="Typography"
                        className="rounded bg-slate-50"
                    />
                </View>
            </View>
            <View className="mt-[16pt] flex items-center gap-[8pt]">
                <Text className="font-bold">Lunch</Text>
                <RadioField name="lunch" value="yes" label="With lunch" />
                <Text>yes</Text>
                <RadioField name="lunch" value="no" label="Without lunch" />
                <Text>no</Text>
            </View>
            <View className="mt-[16pt] flex items-center gap-[8pt]">
                <CheckboxField
                    name="materials"
                    label="Include printed materials"
                />
                <Text>Include printed materials</Text>
            </View>
            <View className="mt-[16pt] flex flex-col gap-[4pt]">
                <Text className="font-bold">Questions</Text>
                <TextField
                    name="questions"
                    label="Questions"
                    multiline
                    rows={5}
                    className="rounded bg-slate-50"
                />
            </View>
            <ButtonField
                name="reset"
                label="Clear the form"
                action="reset"
                className="mt-[16pt]"
            />
        </Page>
    </Document>
)
