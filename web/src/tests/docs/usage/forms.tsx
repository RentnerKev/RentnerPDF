// Snippets of docs/usage.md: form fields.
import { createEngine, Text } from '@rentnerkev/pdf'

// #region fields
import {
    ButtonField,
    CheckboxField,
    Document,
    Page,
    RadioField,
    SelectField,
    TextField,
    View,
} from '@rentnerkev/pdf'

export function Registration({ name }: { name: string }) {
    return (
        <Document title="Registration" lang="en">
            <Page size="A4" className="p-[20mm] text-sm">
                <View className="space-y-4">
                    <View className="grid grid-cols-2 gap-4">
                        <TextField name="name" label="Name" value={name} />
                        <SelectField
                            name="day"
                            label="Day"
                            options={['Monday', 'Tuesday']}
                        />
                    </View>
                    <RadioField
                        name="lunch"
                        label="Lunch"
                        options={['With meat', 'Vegetarian', 'None']}
                        value="Vegetarian"
                    />
                    <TextField name="note" label="Note" multiline rows={5} />
                    <CheckboxField
                        name="terms"
                        label="I accept the terms"
                        required
                    />
                    <ButtonField label="Clear the form" action="reset" />
                </View>
            </Page>
        </Document>
    )
}
// #endregion fields

const styled = (
    // #region labels
    <View className="space-y-4">
        <TextField
            name="city"
            label="City"
            className="rounded bg-gray-50"
            classNames={{ root: 'w-1/2', label: 'font-bold text-xs' }}
        />
        <TextField
            name="reference"
            label="Reference"
            className="w-40"
            classNames={{ root: 'flex-row items-baseline gap-2' }}
        />
        <RadioField
            name="size"
            label="Size"
            options={['S', 'M', 'L']}
            className="flex-row gap-4"
        />
        <View className="flex items-baseline gap-2">
            <Text>I order</Text>
            <TextField
                name="pieces"
                label="Pieces"
                hideLabel
                className="w-12"
            />
            <Text>pieces.</Text>
        </View>
    </View>
    // #endregion labels
)

const engine = await createEngine()
const result = await engine.renderDetailed(<Registration name="Erika Muster" />)
const labels = await engine.renderDetailed(
    <Document>
        <Page size="A4">{styled}</Page>
    </Document>,
)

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

export { labels, result, second }
