import type { HelloScenario } from './Types/scenario.ts'

export const helloScenario: HelloScenario = {
    id: 's1',
    kind: 'hello',
    title: 'Hello world, one page',
    pages: 1,
    text: 'Hello, world!',
    expectedText: ['Hello, world!'],
    allText: ['Hello, world!'],
}
