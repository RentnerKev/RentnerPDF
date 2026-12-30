// Schemas as libraries type them: the interface below is that of
// https://standardschema.dev/schema, which their schemas extend.
import type { StandardSchema } from '../../index.ts'

interface StandardSchemaV1<Input = unknown, Output = Input> {
    readonly '~standard': {
        readonly version: 1
        readonly vendor: string
        readonly validate: (
            value: unknown,
            options?: { readonly libraryOptions?: Record<string, unknown> },
        ) => Result<Output> | Promise<Result<Output>>
        readonly types?:
            { readonly input: Input; readonly output: Output } | undefined
    }
}

type Result<Output> =
    | { readonly value: Output; readonly issues?: undefined }
    | { readonly issues: readonly Issue[] }

interface Issue {
    readonly message: string
    readonly path?: readonly (PropertyKey | PathSegment)[] | undefined
}

interface PathSegment {
    readonly key: PropertyKey
}

/** Changes the value: a number as text becomes a number. */
export declare const customerSchema: StandardSchemaV1<
    { id: string },
    { id: number }
>
export declare const labelSchema: StandardSchemaV1<{ label: string }>

/** The schemas of some libraries are functions. */
declare const callable: ((value: unknown) => unknown) &
    StandardSchemaV1<string, URL>

export const schemas: readonly StandardSchema[] = [
    customerSchema,
    labelSchema,
    callable,
]
export const urls: StandardSchema<URL> = callable
// @ts-expect-error -- the output has another type
export const dates: StandardSchema<Date> = callable
