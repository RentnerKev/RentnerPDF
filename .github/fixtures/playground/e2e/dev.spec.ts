import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import {
    cursorLine,
    download,
    expectRendered,
    problems,
    revealProblem,
    sourceOf,
    summary,
} from './playground.ts'

// `bun run playground:dev -- --file <app>/src/invoice.tsx`: the app's own
// document file renders, a change on disk to one of its imports re-renders
// it without a reload, and problems name the app's files and lines.

const appDir = process.env.APP_DIR
const totalFile = (): string => join(appDir ?? '', 'src/components/Total.tsx')
const totalLabel = 'src/components/Total.tsx'

/** `Total.tsx` with `body` as the component's body. */
const totalOf = (body: readonly string[]) =>
    sourceOf([
        "import { Text } from '@rentnerkev/pdf'",
        '',
        'export function Total({ amount }: { readonly amount: number }) {',
        ...body,
        '}',
        '',
    ])

let original = ''

test.beforeAll(() => {
    if (appDir === undefined) throw new Error('APP_DIR is not set')
    original = readFileSync(totalFile(), 'utf8')
})

test.afterEach(() => {
    writeFileSync(totalFile(), original)
})

test('previews an app file and follows changes on disk', async ({ page }) => {
    await page.goto('/')
    await expectRendered(page)
    await page
        .getByRole('combobox', { name: 'Document' })
        .selectOption('app:src-invoice-tsx')
    await expectRendered(page)
    await expect(
        page.getByText('src/invoice.tsx (read-only, from disk)'),
    ).toBeVisible()
    await expect(page.locator('.cm-content')).toHaveAttribute(
        'aria-readonly',
        'true',
    )
    await expect(problems(page)).toContainText('No errors, warnings')

    // A warning in an imported file: located there and shown on a click.
    const warned = totalOf([
        '    return (',
        '        <Text className="mt-4 not-a-utility">Total: {amount} EUR</Text> // warns',
        '    )',
    ])
    const previous = (await download(page).getAttribute('href')) ?? ''
    writeFileSync(totalFile(), warned.text)
    await expect(problems(page)).toContainText('UNKNOWN_CLASS')
    await expect(download(page)).not.toHaveAttribute('href', previous)
    await expectRendered(page)
    const line = warned.line('warns')
    await revealProblem(page, `${totalLabel}:${line}`)
    await expect(
        page.getByText(`${totalLabel} (read-only, from disk)`),
    ).toBeVisible()
    await expect(cursorLine(page)).toHaveText(String(line))

    // A syntax error in the imported file is a build error located there.
    const broken = totalOf([
        '    return <Text>Total: {amount} EUR</Text>) // breaks',
    ])
    writeFileSync(totalFile(), broken.text)
    await expect(problems(page)).toContainText('Build error')
    await expect(
        problems(page).getByRole('button', {
            name: new RegExp(`^${totalLabel}:${broken.line('breaks')}\\b`),
        }),
    ).toBeVisible()
    await expect(summary(page)).toHaveText(/^Failed/)

    // Fixed again: the preview renders without a page reload.
    const navigations: string[] = []
    page.on('framenavigated', (frame) => {
        if (frame === page.mainFrame()) navigations.push(frame.url())
    })
    writeFileSync(totalFile(), original)
    await expectRendered(page)
    await expect(problems(page)).toContainText('No errors, warnings')
    expect(navigations).toEqual([])
})
