// Checks the input of a preview with a schema of the application.
import type {
    SchemaOutput,
    StandardSchema,
    StandardSchemaIssue,
} from './Types/standard-schema.types.ts'

const MAX_FIELDS = 5
const MAX_LENGTH = 300
const NAME = /^[\p{L}_$][\p{L}\p{N}_$]*$/u

/** The checked value, or the fields that do not match. */
export async function checkInput<Schema extends StandardSchema>(
    schema: Schema,
    input: unknown,
): Promise<
    { readonly value: SchemaOutput<Schema> } | { readonly wrong: string }
>
export async function checkInput(
    schema: StandardSchema,
    input: unknown,
): Promise<{ readonly value: unknown } | { readonly wrong: string }> {
    const result = await schema['~standard'].validate(input)
    return result.issues === undefined
        ? { value: result.value }
        : { wrong: fieldsOf(result.issues) }
}

/** Fails for a schema that has no way to check a value. */
export function assertSchema(schema: StandardSchema, taker: string): void {
    // JavaScript can pass anything, and older versions of the libraries
    // have schemas without it.
    const { validate } =
        (schema as Partial<StandardSchema> | null)?.['~standard'] ?? {}
    if (typeof validate === 'function') return
    throw new TypeError(
        `\`schema\` of ${taker} needs a schema that follows Standard Schema, such as one of Zod 3.24, Valibot 1 or ArkType 2`,
    )
}

/**
 * The fields of the issues, such as `customer, items[0].price`. Their messages
 * stay out, because they can repeat the values.
 */
function fieldsOf(issues: readonly StandardSchemaIssue[]): string {
    const fields = [...new Set(issues.map(fieldOf))]
    const shown = fields.slice(0, MAX_FIELDS).join(', ').slice(0, MAX_LENGTH)
    const rest = fields.length - MAX_FIELDS
    return rest > 0 ? `${shown} and ${rest} more` : shown
}

function fieldOf({ path = [] }: StandardSchemaIssue): string {
    let field = ''
    for (const segment of path) {
        const key = typeof segment === 'object' ? segment.key : segment
        const name = String(key)
        if (typeof key === 'number') field += `[${name}]`
        else if (!NAME.test(name)) field += `[${JSON.stringify(name)}]`
        else field += field === '' ? name : `.${name}`
    }
    return field === '' ? 'the input itself' : field
}
