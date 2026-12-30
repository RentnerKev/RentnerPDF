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
const bold = { label: 'font-bold' }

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
            <View className="mt-[24pt] space-y-[16pt]">
                <View className="grid grid-cols-2 gap-[16pt]">
                    <TextField
                        name="participant"
                        label="Participant name"
                        required
                        className="rounded bg-slate-50"
                        classNames={bold}
                    />
                    <SelectField
                        name="session"
                        label="Session"
                        options={sessions}
                        value="Typography"
                        className="rounded bg-slate-50"
                        classNames={bold}
                    />
                </View>
                <RadioField
                    name="lunch"
                    label="Lunch"
                    options={['With meat', 'Vegetarian', 'None']}
                    className="flex-row gap-[16pt]"
                    classNames={bold}
                />
                <CheckboxField
                    name="materials"
                    label="Include printed materials"
                />
                <TextField
                    name="questions"
                    label="Questions"
                    multiline
                    rows={5}
                    className="rounded bg-slate-50"
                    classNames={bold}
                />
                <ButtonField label="Clear the form" action="reset" />
            </View>
        </Page>
    </Document>
)
