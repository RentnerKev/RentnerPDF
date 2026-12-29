/** @jsxImportSource react */
import {
    memo,
    useId,
    type ReactElement,
    type CSSProperties,
    type ChangeEvent,
} from 'react'
import type { PdfFormField, PdfFormValues } from '../../../../viewer/core.ts'
import type { ViewerPart } from '../viewer-styles.ts'

/** The part of a form control or an option that the types of React lack. */
interface Input {
    readonly value: string
}

interface FieldProps {
    readonly fields: readonly PdfFormField[]
    readonly values: PdfFormValues
    readonly onChange: (field: PdfFormField, value: string) => void
    readonly part: ViewerPart
    readonly scale: number
}

// Keep widgets out of the embedding application's form. Group radios by
// this viewer layer only. Edits are shared across pages by AcroForm name.
export const ViewerFields = memo(function ViewerFields({
    fields,
    values,
    onChange,
    part,
    scale,
}: FieldProps): ReactElement {
    const id = useId()
    const radioPart = part('formField', 'formRadio')
    const checkboxPart = part('formField', 'formCheckbox')
    const selectPart = part('formField', 'formSelect')
    const textPart = part('formField', 'formText')
    return (
        <>
            {fields.map((field, index) => {
                const value = Object.hasOwn(values, field.name)
                    ? values[field.name]!
                    : field.value
                const style: CSSProperties = {
                    position: 'absolute',
                    margin: 0,
                    top: field.y * scale,
                    left: field.x * scale,
                    width: field.width * scale,
                    height: field.height * scale,
                    fontSize: Math.min(12, field.height * 0.68) * scale,
                }
                const props = {
                    style,
                    form: id + '-isolated',
                    disabled: field.readOnly,
                    'aria-label': field.label || field.name,
                    'aria-required': field.required,
                    // Browsers must not put a saved password into the PDF.
                    autoComplete: field.password ? 'new-password' : 'off',
                }
                function change(
                    e: ChangeEvent<
                        | HTMLInputElement
                        | HTMLTextAreaElement
                        | HTMLSelectElement
                    >,
                ) {
                    const { value, selectedOptions } =
                        e.currentTarget as unknown as Input & {
                            readonly selectedOptions: ArrayLike<Input>
                        }
                    onChange(
                        field,
                        field.multiple
                            ? Array.from(
                                  selectedOptions,
                                  (option) => option.value,
                              ).join('\n')
                            : value,
                    )
                }
                if (field.type === 'checkbox' || field.type === 'radio') {
                    const radio = field.type === 'radio'
                    const checked = value === (field.exportValue ?? 'Yes')
                    return (
                        <input
                            key={index}
                            {...props}
                            {...(radio ? radioPart : checkboxPart)}
                            type={field.type}
                            name={radio ? id + field.name : undefined}
                            checked={checked}
                            onClick={
                                radio && checked && !field.noToggleToOff
                                    ? () => onChange(field, '')
                                    : undefined
                            }
                            onChange={() =>
                                onChange(
                                    field,
                                    checked && !radio
                                        ? ''
                                        : (field.exportValue ?? 'Yes'),
                                )
                            }
                        />
                    )
                }
                if (field.type === 'select') {
                    const options = field.options ?? []
                    if (field.editable) {
                        const list = id + '-options-' + index
                        return (
                            <span key={index}>
                                <input
                                    {...props}
                                    {...selectPart}
                                    list={list}
                                    value={value}
                                    onChange={change}
                                />
                                <datalist id={list}>
                                    {options.map((option, i) => (
                                        <option key={i} value={option.value}>
                                            {option.label}
                                        </option>
                                    ))}
                                </datalist>
                            </span>
                        )
                    }
                    const { multiple } = field
                    const selected = multiple ? value.split('\n') : value
                    return (
                        <select
                            key={index}
                            {...props}
                            {...selectPart}
                            multiple={multiple}
                            value={selected}
                            onChange={change}
                            size={
                                field.list
                                    ? Math.max(2, Math.floor(field.height / 14))
                                    : undefined
                            }
                        >
                            {!multiple &&
                                !options.some(
                                    (option) => option.value === value,
                                ) && <option value={value}>{value}</option>}
                            {options.map((option, i) => (
                                <option key={i} value={option.value}>
                                    {option.label}
                                </option>
                            ))}
                        </select>
                    )
                }
                const text = {
                    ...props,
                    ...textPart,
                    value,
                    maxLength: field.maxLength,
                    onChange: change,
                }
                if (field.multiline && !field.password)
                    return (
                        <textarea
                            key={index}
                            {...text}
                            style={{ ...style, resize: 'none' }}
                        />
                    )
                return (
                    <input
                        key={index}
                        {...text}
                        type={field.password ? 'password' : 'text'}
                    />
                )
            })}
        </>
    )
})
