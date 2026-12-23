import { describe, expect, test } from 'bun:test'
import { childArgv, parseChildArgs } from '../../lib/child-args.ts'
import { childResult, isWarmResult, resultLine } from '../../lib/results.ts'
import { parseRunArgs } from '../../lib/run-args.ts'

describe('parseRunArgs', () => {
    test('defaults to every scenario, library and available runtime', () => {
        const args = parseRunArgs([], ['bun'])
        expect(args.scenarios).toEqual([
            's1',
            's2',
            's3',
            's4',
            's5',
            's6',
            's7',
            's8',
            's9',
            's11',
            's12',
            's13',
        ])
        expect(args.libraries).toEqual([
            'react-pdf',
            'pdfmake',
            'pdfkit',
            'jspdf',
            'pdf-lib',
            'typst',
            'rentnerpdf',
            'rentnerpdf-batch',
            'rentnerpdf-wasm',
            'rentnerpdf-factories',
            'rentnerpdf-react',
        ])
        expect(args.runtimes).toEqual(['bun'])
        expect(args.coldRuns).toBe(10)
        expect(args.quick).toBe(false)
    })

    test('parses lists and the quick flag in any order', () => {
        const args = parseRunArgs(
            [
                '--quick',
                '--scenario',
                's2',
                '--library',
                'pdfmake',
                '--runtime',
                'node',
            ],
            ['bun', 'node'],
        )
        expect(args).toMatchObject({
            scenarios: ['s2'],
            libraries: ['pdfmake'],
            runtimes: ['node'],
            quick: true,
            coldRuns: 3,
        })
    })

    test('rejects unknown values and options', () => {
        expect(() => parseRunArgs(['--scenario', 's99'], ['bun'])).toThrow(
            'unknown scenario',
        )
        expect(() => parseRunArgs(['--fast', 'yes'], ['bun'])).toThrow(
            'unknown option',
        )
        expect(() => parseRunArgs(['--cold-runs', '-1'], ['bun'])).toThrow(
            'non-negative integer',
        )
        expect(() => parseRunArgs(['--out'], ['bun'])).toThrow('missing value')
    })

    test('selects the fixed batch independently of quick mode', () => {
        expect(parseRunArgs(['--s8-reference'], ['bun'])).toMatchObject({
            s8Reference: true,
            scenarios: ['s8'],
        })
        expect(() =>
            parseRunArgs(['--s8-reference', '--quick'], ['bun']),
        ).toThrow('cannot be combined')
    })

    test('selects only the 10,000-invoice batch for the rounds of a pair', () => {
        expect(parseRunArgs(['--s8-large'], ['bun'])).toMatchObject({
            s8Large: true,
            scenarios: ['s8'],
        })
        for (const other of ['--quick', '--s8-reference'])
            expect(() => parseRunArgs(['--s8-large', other], ['bun'])).toThrow(
                'cannot be combined',
            )
    })
})

describe('child arguments', () => {
    test('round-trip through argv', () => {
        const args = {
            library: 'react-pdf',
            scenario: 's1',
            mode: 'warm',
            quick: true,
            out: 'a.pdf',
        } as const
        expect(parseChildArgs(childArgv(args))).toEqual(args)
    })
})

describe('resultLine', () => {
    test('takes the last RESULT line and ignores library output', () => {
        const stdout =
            'warning from a library\nRESULT {"a":1}\nRESULT {"a":2}\n'
        expect(resultLine(stdout)).toEqual({ a: 2 })
    })

    test('fails without a RESULT line', () => {
        expect(() => resultLine('nothing')).toThrow('no RESULT line')
    })

    test('childResult reports a missing or broken RESULT line instead of throwing', () => {
        expect(childResult('RESULT {"a":1}\n')).toEqual({ value: { a: 1 } })
        expect(childResult('nothing')).toEqual({
            error: 'child printed no RESULT line',
        })
        expect(childResult('RESULT {"a":')).toEqual({
            error: expect.any(String),
        })
    })

    test('isWarmResult rejects incomplete objects', () => {
        expect(isWarmResult({ setupMs: 1 })).toBe(false)
    })
})
