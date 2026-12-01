import { describe, expect, test } from 'bun:test'
import { childArgv, parseChildArgs } from '../../lib/child-args.ts'
import { isWarmResult, resultLine } from '../../lib/results.ts'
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
            's8',
            's9',
            's11',
            's12',
            's13',
        ])
        expect(args.libraries).toEqual([
            'react-pdf',
            'pdfmake',
            'rentnerpdf',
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
        expect(() => parseRunArgs(['--scenario', 's6'], ['bun'])).toThrow(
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

    test('isWarmResult rejects incomplete objects', () => {
        expect(isWarmResult({ setupMs: 1 })).toBe(false)
    })
})
