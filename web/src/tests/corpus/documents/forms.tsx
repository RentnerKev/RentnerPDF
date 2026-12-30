// Form fields in the layout: every kind with its label, its own look and with
// styles, groups of choices, fields without a label on the baseline of a text
// and in a table, in a grid, a header that repeats and a rotated box, over a
// page break, from right to left, and fields with a place of their own.
import {
    ButtonField,
    Cell,
    CheckboxField,
    Document,
    Header,
    ListField,
    Page,
    RadioField,
    Row,
    SelectField,
    Table,
    Text,
    TextField,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const countries = [
    { value: 'DE', label: 'Germany' },
    { value: 'AT', label: 'Austria' },
    'Switzerland',
]
const topics = ['Network', 'Servers', 'Phones', 'Security', 'Websites']
const items = ['Notebook', 'Monitor', 'Docking station']
const small = { label: 'text-xs text-gray-600' }

export function Forms(): PdfElement {
    return (
        <Document
            title="Forms"
            lang="en"
            formFields={[
                {
                    type: 'radio',
                    name: 'placed',
                    label: 'Placed on the page: yes',
                    value: 'yes',
                    checked: true,
                    page: 1,
                    rect: { x: 460, y: 760, width: 14, height: 14 },
                },
                {
                    type: 'select',
                    name: 'place',
                    label: 'Placed on the page: a list that opens',
                    options: countries,
                    value: 'DE',
                    page: 1,
                    rect: { x: 480, y: 758, width: 70, height: 18 },
                },
            ]}
        >
            <Page className="p-[15mm] text-sm">
                <Header className="pb-3 text-xs">
                    <TextField
                        name="reference"
                        label="Reference"
                        value="2026-0042"
                        className="w-24"
                        classNames={{
                            root: 'ml-auto w-fit flex-row items-baseline gap-2',
                        }}
                    />
                </Header>
                <Text role="h1" className="mt-6 text-xl font-bold">
                    Order form
                </Text>
                <View className="mt-3 grid grid-cols-2 gap-3">
                    <TextField
                        name="name"
                        label="Name"
                        value="Erika Beispiel"
                        required
                        classNames={small}
                    />
                    <TextField name="mail" label="E-mail" classNames={small} />
                    <SelectField
                        name="country"
                        label="Country"
                        options={countries}
                        value="AT"
                        classNames={small}
                    />
                    <TextField
                        name="pin"
                        label="PIN"
                        value="1234"
                        password
                        maxLength={6}
                        className="border-0 border-b border-gray-900 px-0"
                        classNames={small}
                    />
                </View>
                <View className="mt-4 flex flex-row items-baseline gap-2">
                    <Text>I order</Text>
                    <TextField
                        name="amount"
                        label="Amount"
                        hideLabel
                        value="12"
                        className="w-14 rounded border-blue-600 bg-blue-50 text-right text-blue-900"
                    />
                    <Text className="text-lg">pieces, delivered</Text>
                    <SelectField
                        name="delivery"
                        label="Delivery"
                        hideLabel
                        options={['today', 'tomorrow']}
                        editable
                        readOnly
                        className="w-28 bg-gray-100"
                    />
                </View>
                <TextField
                    name="note"
                    label="A note for the driver, with the bell, the floor and everything else that helps to find the door in the evening when the reception is closed"
                    multiline
                    rows={4}
                    value={
                        'Please ring twice.\nThe second line is long enough that it has to go on in a third one, because the field is only as wide as the page allows, whatever is written in it.'
                    }
                    className="rounded-md p-2 leading-relaxed"
                    classNames={{ root: 'mt-4' }}
                />
                <View className="mt-4 flex flex-row gap-8">
                    <View className="flex w-36 flex-col gap-2">
                        <CheckboxField
                            name="terms"
                            label="I accept the terms of the order and of the delivery"
                            checked
                        />
                        <CheckboxField
                            name="news"
                            label="Newsletter"
                            checked
                            className="size-5 rounded border-2 border-emerald-700 bg-emerald-50 text-emerald-700"
                        />
                        <CheckboxField
                            name="gift"
                            label="Gift"
                            classNames={{ label: 'text-xs' }}
                        />
                    </View>
                    <View className="flex flex-col gap-2">
                        <RadioField
                            name="payment"
                            label="Payment"
                            options={[
                                'invoice',
                                { value: 'debit', label: 'direct debit' },
                            ]}
                            value="debit"
                            classNames={small}
                        />
                        <RadioField
                            name="floor"
                            label="Floor"
                            options={['1', '2', '3']}
                            className="flex-row gap-3 text-xs"
                        />
                        {['yes', 'no'].map((value) => (
                            <RadioField
                                name="lift"
                                groupLabel="Is there a lift?"
                                label={`Lift: ${value}`}
                                value={value}
                                checked={value === 'yes'}
                                className="size-4 border-red-700 text-red-700"
                            />
                        ))}
                    </View>
                    <ListField
                        name="topics"
                        label="Topics"
                        options={topics}
                        values={['Servers', 'Security']}
                        multiple
                        className="w-28"
                    />
                    <ListField
                        name="size"
                        label="Size"
                        options={['S', 'M', 'L', 'XL']}
                        rows={2}
                        className="w-16"
                    />
                </View>
                <Table
                    columns={[{ width: '1fr' }, { width: 60 }, { width: 90 }]}
                    className="mt-5"
                >
                    <Row header className="bg-gray-100 font-bold">
                        <Cell className="p-1.5">Article</Cell>
                        <Cell className="p-1.5">Pieces</Cell>
                        <Cell className="p-1.5">Color</Cell>
                    </Row>
                    {items.map((item, index) => (
                        <Row className="border-t border-gray-300">
                            <Cell className="p-1.5 align-middle">{item}</Cell>
                            <Cell className="p-1.5">
                                <TextField
                                    name={`pieces-${index + 1}`}
                                    label={`Pieces of ${item}`}
                                    hideLabel
                                    value={String(index + 1)}
                                    className="text-right"
                                />
                            </Cell>
                            <Cell className="p-1.5">
                                <SelectField
                                    name={`color-${index + 1}`}
                                    label={`Color of ${item}`}
                                    hideLabel
                                    options={['black', 'silver']}
                                />
                            </Cell>
                        </Row>
                    ))}
                </Table>
                <View className="mt-5 flex flex-row items-center gap-3">
                    <ButtonField label="Reset" action="reset" />
                    <ButtonField
                        name="send"
                        label="Send the order"
                        action="submit"
                        url="https://example.com/orders"
                        className="flex flex-row items-center gap-1.5 rounded-lg border-blue-800 bg-blue-600 px-4 font-bold text-white"
                    >
                        <View className="size-2 rounded-full bg-white" />
                        <Text>Order now</Text>
                    </ButtonField>
                    <View className="ml-10 rotate-6">
                        <CheckboxField
                            name="rotated"
                            label="Rotated"
                            checked
                        />
                    </View>
                    <TextField
                        name="rtl"
                        label="From right to left"
                        dir="rtl"
                        value="1234"
                        className="w-24"
                    />
                </View>
                <TextField
                    name="comment"
                    label="Comment on the next page"
                    multiline
                    className="h-[90mm]"
                    classNames={{ root: 'mt-6' }}
                />
                <Text className="mt-3">
                    The field above did not fit on the first page.
                </Text>
            </Page>
        </Document>
    )
}
