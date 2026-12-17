import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { acceptanceLabel } from '../../../benchmarks/src/budgets/acceptance.ts'
import {
    acceptance,
    justifications,
} from '../../scripts/ci/performance-acceptance.ts'

describe('performance acceptance', () => {
    test('reads one justification per budget line', () => {
        const body = [
            'Some description.',
            '',
            'Performance-Regression-Accepted: s12-peak-rss: the shaping cache trades 20 MiB for 30 % speed',
            '  Performance-Regression-Accepted: native-binary-size : PDF/A support adds the XMP writer  ',
        ].join('\r\n')
        expect(justifications(body)).toEqual({
            's12-peak-rss': 'the shaping cache trades 20 MiB for 30 % speed',
            'native-binary-size': 'PDF/A support adds the XMP writer',
        })
    })

    test('ignores placeholders, short reasons and other lines', () => {
        const body = [
            'Performance-Regression-Accepted: s2-peak-rss: <why the regression is worth it>',
            'Performance-Regression-Accepted: s2-render-heap: ok',
            'performance-regression-accepted: s4-time-vs-pdfmake: lower case key is not accepted',
            '> Performance-Regression-Accepted: s9: quoted lines do not count either',
        ].join('\n')
        expect(justifications(body)).toEqual({})
    })

    test('needs the label from the event, not from the body', () => {
        const line =
            'Performance-Regression-Accepted: s2-peak-rss: a deliberate trade for faster renders'
        expect(
            acceptance({
                pull_request: {
                    body: `${line}\n${acceptanceLabel}`,
                    labels: [{ name: 'dependencies' }],
                },
            }).label,
        ).toBe(false)
        expect(
            acceptance({
                pull_request: {
                    body: line,
                    labels: [{ name: acceptanceLabel }],
                },
            }),
        ).toEqual({
            label: true,
            justifications: {
                's2-peak-rss': 'a deliberate trade for faster renders',
            },
        })
    })

    test('accepts nothing outside pull requests', () => {
        expect(acceptance({})).toEqual({ label: false, justifications: {} })
        expect(acceptance({ pull_request: { body: null } })).toEqual({
            label: false,
            justifications: {},
        })
    })

    test('re-evaluates on body edits and label removal, not once per label', () => {
        const workflow = Bun.YAML.parse(
            readFileSync(
                new URL('../../workflows/performance.yml', import.meta.url),
                'utf8',
            ),
        ) as { on: { pull_request: { types: string[] } } }
        const { types } = workflow.on.pull_request
        expect(types).toContain('edited')
        expect(types).toContain('unlabeled')
        expect(types).not.toContain('labeled')
    })
})
