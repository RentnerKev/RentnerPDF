// Problems point at the document's source: engine errors and warnings at
// the element's JSX source, errors thrown by the document at the line of
// its module, else at the innermost component with a source.
import { describe, expect, test } from 'bun:test'
import { describeProblems } from '../../../playground/src/lib/document/describe.ts'
import {
    componentStackLocation,
    stackLocation,
} from '../../../playground/src/lib/document/locations.ts'
import {
    buildProblems,
    errorProblem,
    resultProblems,
    syntaxProblems,
} from '../../../playground/src/lib/document/problems.ts'
import { RentnerPdfError } from '../../engine/errors.ts'

const url = 'blob:http://127.0.0.1:4173/4f1d2c3b-0000-4000-8000-000000000000'
const origin = { file: 'invoice.tsx', url }

describe('locations', () => {
    test('reads the module line from V8, SpiderMonkey and JavaScriptCore frames', () => {
        for (const frame of [
            `Error: boom\n    at Total (${url}:42:11)\n    at evaluate (http://127.0.0.1:4173/lib/chunk.js:1:2)`,
            `Total@${url}:42:11\nevaluate@http://127.0.0.1:4173/lib/chunk.js:1:2`,
        ]) {
            expect(stackLocation(frame, origin)).toEqual({
                file: 'invoice.tsx',
                line: 42,
            })
        }
        expect(stackLocation('at x (other.js:1:1)', origin)).toBeUndefined()
        expect(stackLocation(`at x (${url}:3:1)`, { file: 'a.tsx' })).toBe(
            undefined,
        )
    })

    test('takes the innermost component with a source', () => {
        expect(
            componentStackLocation(
                '\n    in Total\n    in Row (at src/pdf/invoice.tsx:18)\n    in Document (at src/pdf/invoice.tsx:3:5)',
            ),
        ).toEqual({ file: 'src/pdf/invoice.tsx', line: 18 })
        expect(componentStackLocation('\n    in Total')).toBeUndefined()
    })
})

describe('problems', () => {
    test('engine errors point at the element source', () => {
        const error = new RentnerPdfError(
            'UNSUPPORTED_IMAGE',
            'Unsupported image',
            'pages[0].children[1]',
            { source: { fileName: 'invoice.tsx', lineNumber: 12 } },
        )
        expect(errorProblem(error, origin)).toMatchObject({
            kind: 'error',
            code: 'UNSUPPORTED_IMAGE',
            path: 'pages[0].children[1]',
            location: { file: 'invoice.tsx', line: 12 },
        })
    })

    test('thrown errors point at the line of the document module', () => {
        const error = Object.assign(new Error('boom'), {
            stack: `Error: boom\n    at Total (${url}:42:11)`,
            componentStack: '\n    in Total (at invoice.tsx:20)',
        })
        expect(errorProblem(error, origin).location).toEqual({
            file: 'invoice.tsx',
            line: 42,
        })
        // Bundled app files have no module lines: the component's source.
        expect(errorProblem(error, { file: 'invoice.tsx' }).location).toEqual({
            file: 'invoice.tsx',
            line: 20,
        })
    })

    test('warnings and wrap diagnostics carry their sources', () => {
        const source = {
            fileName: 'report.tsx',
            lineNumber: 7,
            columnNumber: 9,
        }
        expect(
            resultProblems({
                warnings: [
                    {
                        code: 'UNKNOWN_CLASS',
                        message: 'Unknown class',
                        path: 'pages[0]',
                        className: 'p-44',
                        source,
                    },
                ],
                diagnostics: [
                    {
                        reason: 'KEEP_TOGETHER',
                        message: 'Moved',
                        path: 'pages[0].children[0]',
                        pageIndex: 1,
                        source,
                    },
                ],
            } as never).map((problem) => problem.location),
        ).toEqual([
            { file: 'report.tsx', line: 7, column: 9 },
            { file: 'report.tsx', line: 7, column: 9 },
        ])
    })

    test('the panel labels locations', () => {
        const [view] = describeProblems(
            syntaxProblems(
                [{ message: 'Unexpected token', line: 2, column: 7 }],
                'invoice.tsx',
            ),
        )
        expect(view).toMatchObject({
            label: 'Syntax error',
            location: {
                file: 'invoice.tsx',
                line: 2,
                column: 7,
                label: 'invoice.tsx:2:7',
            },
        })
    })

    test('build errors point at the app file that failed', () => {
        const views = describeProblems(
            buildProblems(
                [
                    {
                        message: 'Unexpected token',
                        file: 'src/components/Total.tsx',
                        line: 4,
                        column: 39,
                    },
                    { message: 'Could not resolve "./missing"', line: 2 },
                    { message: 'The bundler stopped' },
                ],
                'src/invoice.tsx',
            ),
        )
        expect(views.map((view) => [view.label, view.location?.label])).toEqual(
            [
                ['Build error', 'src/components/Total.tsx:4:39'],
                ['Build error', 'src/invoice.tsx:2'],
                ['Build error', undefined],
            ],
        )
    })
})
