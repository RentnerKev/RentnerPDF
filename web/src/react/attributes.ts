// Explicit prop serialization for the `rpdf-*` markup (D-09). React renders
// strings and numbers on custom elements and drops objects, arrays,
// functions and `false`, so every IR field becomes a string attribute here:
// `className` stays `className` (React writes `class`), `style` becomes the
// JSON attribute `style-json` (the IR's numbers are points, not React's
// pixels), booleans are `''` and `'false'`, structured values JSON. Names
// are the IR field names in kebab case (`cellClassName` → `cell-class-name`).

/** The attributes of an `rpdf-*` element, as React props. */
type MarkupProps = Record<string, string>

const attributeNames = new Map<string, string>()

const kebab = (name: string): string => {
    let attribute = attributeNames.get(name)
    if (attribute === undefined) {
        attribute = name.replace(
            /[A-Z]/g,
            (letter) => `-${letter.toLowerCase()}`,
        )
        attributeNames.set(name, attribute)
    }
    return attribute
}

export function attributeValue(value: unknown): string {
    switch (typeof value) {
        case 'string':
            return value
        case 'number':
        case 'bigint':
            return String(value)
        case 'boolean':
            return value ? '' : 'false'
        default:
            return JSON.stringify(value)
    }
}

/**
 * The markup attributes of an IR node's fields. React renders the node's
 * children and text as content. The registry encodes table data separately;
 * unset fields take no attribute.
 */
export function markupProps(fields: object): MarkupProps {
    const props: MarkupProps = {}
    const record = fields as Record<string, unknown>
    for (const name in record) {
        const value = record[name]
        if (
            value === undefined ||
            name === 't' ||
            name === 'children' ||
            name === 'text' ||
            name === 'data'
        ) {
            continue
        }
        if (name === 'className') {
            props.className = attributeValue(value)
        } else if (name === 'style') {
            props['style-json'] = JSON.stringify(value)
        } else {
            props[kebab(name)] = attributeValue(value)
        }
    }
    return props
}
