/** @jsxImportSource react */
import {
    useId,
    type ReactElement,
    type CSSProperties,
    type ChangeEvent,
} from 'react'
import type { PdfFormField } from '../viewer/core.ts'
import type { ViewerForms } from './Hooks/useViewerForms.ts'
import type { ViewerPart } from './viewer-styles.ts'

interface FieldProps {
    readonly fields: readonly PdfFormField[]
    readonly forms: ViewerForms
    readonly part: ViewerPart
    readonly scale: number
}

// Keep widgets out of the embedding application's form. Group radios by
// this viewer layer only. Edits are shared across pages by AcroForm name.
export function ViewerFields({
    fields,
    forms,
    part,
    scale,
}: FieldProps): ReactElement {
    const id = useId()
    return (
        <>
            {fields.map((field, index) => {
                const value = Object.hasOwn(forms.values, field.name)
                    ? forms.values[field.name]!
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
                    disabled: field.readOnly || field.password,
                    'aria-label': field.label || field.name,
                    'aria-required': field.required,
                    autoComplete: 'off',
                }
                const change = (
                    e: ChangeEvent<
                        | HTMLInputElement
                        | HTMLTextAreaElement
                        | HTMLSelectElement
                    >,
                ) =>
                    forms.change(
                        field,
                        (e.currentTarget as unknown as { value: string }).value,
                    )
                if (field.type === 'checkbox' || field.type === 'radio') {
                    const radio = field.type === 'radio'
                    const checked = value === (field.exportValue ?? 'Yes')
                    return (
                        <input
                            key={index}
                            {...props}
                            {...part(
                                'formField',
                                radio ? 'formRadio' : 'formCheckbox',
                            )}
                            type={field.type}
                            name={radio ? id + field.name : undefined}
                            checked={checked}
                            onClick={
                                radio && checked && !field.noToggleToOff
                                    ? () => forms.change(field, '')
                                    : undefined
                            }
                            onChange={() =>
                                forms.change(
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
                                    {...part('formField', 'formSelect')}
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
                    return (
                        <select
                            key={index}
                            {...props}
                            {...part('formField', 'formSelect')}
                            value={value}
                            onChange={change}
                            size={
                                field.list
                                    ? Math.max(2, Math.floor(field.height / 14))
                                    : undefined
                            }
                        >
                            {!options.some(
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
                    ...part('formField', 'formText'),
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
}
