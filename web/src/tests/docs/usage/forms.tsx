// Snippets of docs/usage.md: form fields.
import { createEngine } from '@rentnerkev/pdf'

// #region fields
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

export function Registration({ name }: { name: string }) {
    return (
        <Document title="Registration" lang="en">
            <Page size="A4" className="p-[20mm] text-sm">
                <View className="grid grid-cols-2 gap-4">
                    <View className="flex flex-col gap-1">
                        <Text>Name</Text>
                        <TextField name="name" label="Name" value={name} />
                    </View>
                    <View className="flex flex-col gap-1">
                        <Text>Day</Text>
                        <SelectField
                            name="day"
                            label="Day"
                            options={['Monday', 'Tuesday']}
                        />
                    </View>
                </View>
                <View className="mt-4 flex items-center gap-2">
                    <RadioField name="meal" value="yes" label="With lunch" />
                    <Text>With lunch</Text>
                    <RadioField name="meal" value="no" label="Without lunch" />
                    <Text>Without lunch</Text>
                </View>
                <View className="mt-4 flex items-center gap-2">
                    <CheckboxField name="terms" label="Terms" required />
                    <Text>I accept the terms</Text>
                </View>
                <TextField
                    name="note"
                    label="Note"
                    multiline
                    rows={5}
                    className="mt-4 rounded bg-gray-50"
                />
                <ButtonField
                    name="reset"
                    label="Clear the form"
                    action="reset"
                    className="mt-4"
                />
            </Page>
        </Document>
    )
}
// #endregion fields

const engine = await createEngine()
const result = await engine.renderDetailed(<Registration name="Erika Muster" />)

// #region placed
const placed = (
    <Document
        formFields={[
            {
                type: 'text',
                name: 'signature-place',
                label: 'Place',
                page: 1,
                rect: { x: 40, y: 700, width: 180, height: 18 },
            },
        ]}
    >
        <Page size="A4" />
    </Document>
)
// #endregion placed

const second = await engine.renderDetailed(placed)

export { result, second }
