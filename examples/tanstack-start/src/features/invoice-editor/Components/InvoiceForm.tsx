import type { InvoiceEditorLogicResult } from '../Types/invoice-editor.types.ts'
import { Field } from './Field.tsx'

export function InvoiceForm({
    state: { draft },
    handler,
    refs,
}: InvoiceEditorLogicResult) {
    return (
        <form
            ref={refs.form}
            onSubmit={(event) => event.preventDefault()}
            className="space-y-4 overflow-y-auto p-6"
        >
            <Field
                label="Invoice number"
                name="number"
                maxLength={40}
                value={draft.number}
                onChange={({ target }) =>
                    handler.handleChange({ number: target.value })
                }
            />
            <Field
                label="Customer"
                name="customer"
                maxLength={200}
                value={draft.customer}
                onChange={({ target }) =>
                    handler.handleChange({ customer: target.value })
                }
            />
            {draft.items.map((item, index) => (
                <fieldset key={index} className="space-y-2">
                    <Field
                        label={`Item ${index + 1}`}
                        name={`description-${index}`}
                        maxLength={500}
                        value={item.description}
                        onChange={({ target }) =>
                            handler.handleItemChange(index, {
                                description: target.value,
                            })
                        }
                    />
                    <div className="grid grid-cols-2 gap-2">
                        <Field
                            label="Quantity"
                            type="number"
                            min={0}
                            max={10_000}
                            value={item.quantity}
                            onChange={({ target }) =>
                                handler.handleItemChange(index, {
                                    quantity: Math.trunc(Number(target.value)),
                                })
                            }
                        />
                        <Field
                            label="Unit price in €"
                            type="number"
                            min={0}
                            step={0.01}
                            value={item.unitCents / 100}
                            onChange={({ target }) =>
                                handler.handleItemChange(index, {
                                    unitCents: Math.round(
                                        Number(target.value) * 100,
                                    ),
                                })
                            }
                        />
                    </div>
                </fieldset>
            ))}
            <button
                type="button"
                disabled={draft.items.length === 200}
                onClick={handler.handleAddItem}
                className="rounded border border-gray-300 px-3 py-1.5 text-sm"
            >
                Add item
            </button>
        </form>
    )
}
