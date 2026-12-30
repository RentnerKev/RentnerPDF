/**
 * The part of a schema that `previewResponse()` uses, as
 * [Standard Schema](https://standardschema.dev) describes it. The schemas of
 * Zod, Valibot and ArkType have it, among others.
 */
export interface StandardSchema<Output = unknown> {
    readonly '~standard': {
        readonly version: 1
        readonly validate: (
            value: unknown,
        ) =>
            StandardSchemaResult<Output> | Promise<StandardSchemaResult<Output>>
    }
}

export type StandardSchemaResult<Output> =
    | { readonly value: Output; readonly issues?: undefined }
    | { readonly issues: readonly StandardSchemaIssue[] }

export interface StandardSchemaIssue {
    readonly message: string
    readonly path?:
        readonly (PropertyKey | { readonly key: PropertyKey })[] | undefined
}

/** The type of the values that `Schema` lets through; `unknown` without one. */
export type SchemaOutput<Schema extends StandardSchema | undefined> =
    Schema extends StandardSchema<infer Output> ? Output : unknown
