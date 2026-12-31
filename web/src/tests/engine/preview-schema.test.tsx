// `schema` of both `previewResponse()` functions: checked input, refused
// input and schemas with asynchronous checks.
import { describe, expect, test } from 'bun:test'
import type {
    SchemaOutput,
    StandardSchema,
    StandardSchemaIssue,
    StandardSchemaResult,
} from '../../engine/Types/standard-schema.types.ts'
import {
    Document,
    Page,
    type PreviewHttpRequest,
    previewResponse,
    type PreviewResponseOptions,
    renderPreview,
    Text,
} from '../../index.ts'
import { previewResponse as reactPreviewResponse } from '../../react.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'

interface Draft {
    readonly customer: string
    readonly due: Date
}

function schemaOf<Output>(
    validate: StandardSchema<Output>['~standard']['validate'],
): StandardSchema<Output> {
    return { '~standard': { version: 1, validate } }
}

function refusing(...issues: StandardSchemaIssue[]): StandardSchema<Draft> {
    return schemaOf<Draft>(() => ({ issues }))
}

function parseDraft(input: unknown): StandardSchemaResult<Draft> {
    const { customer, due } = input as Record<string, unknown>
    return typeof customer === 'string' && typeof due === 'string'
        ? { value: { customer: customer.trim(), due: new Date(due) } }
        : {
              issues: [
                  { message: `not ${String(customer)}`, path: ['customer'] },
              ],
          }
}

const draftSchema = schemaOf(parseDraft)
const posted = { customer: ' Example Ltd ', due: '2026-12-30T00:00:00.000Z' }

function invoice({ customer, due }: Draft) {
    return (
        <Document>
            <Page size="A6">
                <Text>{`${customer}: ${due.getUTCFullYear()}`}</Text>
            </Page>
        </Document>
    )
}

function post(body: unknown): Request {
    return new Request('http://localhost/api/invoice-preview', {
        method: 'POST',
        body: JSON.stringify(body),
    })
}

type Respond = <Schema extends StandardSchema>(
    request: PreviewHttpRequest,
    document: (
        input: SchemaOutput<Schema>,
    ) => ReturnType<typeof invoice> | Response,
    options: PreviewResponseOptions<Schema>,
) => Promise<Response>

const entries: [string, Respond][] = [
    ['@rentnerkev/pdf', previewResponse],
    [
        '@rentnerkev/pdf/react',
        (request, document, options) =>
            reactPreviewResponse(
                request,
                (input) => {
                    const made = document(input)
                    return made instanceof Response ? made : toReact(made)
                },
                options,
            ),
    ],
]

describe.each(entries)(
    'schema of previewResponse() of %s',
    (_entry, respond) => {
        test.each([
            ['a schema', draftSchema],
            [
                'an asynchronous schema',
                schemaOf(async (input) => {
                    await Bun.sleep(1)
                    return parseDraft(input)
                }),
            ],
            [
                'a schema that is a function',
                Object.assign(() => undefined, draftSchema),
            ],
        ])('gives the document the value of %s', async (_name, schema) => {
            const inputs: Draft[] = []
            const response = await respond(
                post({ input: posted, request: '' }),
                (draft) => {
                    inputs.push(draft)
                    return invoice(draft)
                },
                { schema },
            )
            expect(response.status).toBe(200)
            const draft = { customer: 'Example Ltd', due: new Date(posted.due) }
            expect(inputs).toEqual([draft])
            const expected = await renderPreview(invoice(draft))
            expect(same(await response.bytes(), expected)).toBe(true)
        })

        test('refuses other input without its values', async () => {
            let calls = 0
            const response = await respond(
                post({ input: { customer: 4711 }, request: '' }),
                (draft) => {
                    calls++
                    return invoice(draft)
                },
                { schema: draftSchema, headers: { 'x-own': 'yes' } },
            )
            expect(response.status).toBe(400)
            expect(Object.fromEntries(response.headers)).toEqual({
                'cache-control': 'no-store',
                'content-type': 'text/plain; charset=utf-8',
                'x-own': 'yes',
            })
            expect(await response.text()).toBe(
                'The input does not match the schema of previewResponse(): customer',
            )
            expect(calls).toBe(0)
        })

        test('names the fields', async () => {
            const message = 'Secret Ltd is no customer'
            async function fieldsOf(
                ...paths: StandardSchemaIssue['path'][]
            ): Promise<string | undefined> {
                const response = await respond(
                    post({ input: {}, request: '' }),
                    invoice,
                    {
                        schema: refusing(
                            ...paths.map((path) => ({ message, path })),
                        ),
                    },
                )
                expect(response.status).toBe(400)
                return (await response.text()).split('(): ')[1]
            }
            expect(
                await fieldsOf(
                    ['items', 0, 'price'],
                    // Valibot gives an object for each part.
                    [{ key: 'items' }, { key: 12 }, { key: 'price' }],
                    ['prices', 'per hour'],
                    ['items', 0, 'price'],
                    [],
                ),
            ).toBe(
                'items[0].price, items[12].price, prices["per hour"], the input itself',
            )
            expect(await fieldsOf(undefined)).toBe('the input itself')
            expect(
                await fieldsOf(
                    ...Array.from({ length: 9 }, (_, i) => [`f${i}`]),
                ),
            ).toBe('f0, f1, f2, f3, f4 and 4 more')
            const long = await fieldsOf(['x'.repeat(10_000)])
            expect(long).toHaveLength(300)
        })

        test('comes after the checks of the request', async () => {
            const schema = schemaOf<Draft>(() => {
                throw new Error('The schema ran')
            })
            const large = 'x'.repeat(4 * 1024 * 1024)
            const statuses = await Promise.all(
                [
                    { input: large, request: '' },
                    { input: posted },
                    { request: '' },
                ].map(async (body) => {
                    const { status } = await respond(post(body), invoice, {
                        schema,
                    })
                    return status
                }),
            )
            expect(statuses).toEqual([413, 400, 400])
            expect(
                await settle(
                    respond(post({ input: posted, request: '' }), invoice, {
                        schema,
                    }),
                ),
            ).toEqual(new Error('The schema ran'))
        })

        test('says what a schema needs', async () => {
            const schemas = [{}, () => true, { '~standard': {} }, null]
            const failures = await Promise.all(
                schemas.map((schema) =>
                    settle(
                        respond(post({ input: posted, request: '' }), invoice, {
                            // Zod 3.23 and JavaScript get here.
                            schema: schema as unknown as StandardSchema<Draft>,
                        }),
                    ),
                ),
            )
            for (const failure of failures) {
                expect(failure).toBeInstanceOf(TypeError)
                expect(String(failure)).toContain(
                    '`schema` of previewResponse() needs a schema that follows Standard Schema',
                )
            }
        })
    },
)
