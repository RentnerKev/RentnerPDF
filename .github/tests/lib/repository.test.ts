import { expect, test } from 'bun:test'
import { validRepositoryPolicy } from '../../scripts/lib/repository.ts'

test('requires matching suite repository and package identities', () => {
    for (const name of ['PDF'])
        expect(
            validRepositoryPolicy({
                repository: `RentnerKev/Rentner${name}`,
                packageName: `@rentnerkev/${name.toLowerCase()}`,
            }),
        ).toBe(true)
    for (const value of [
        null,
        [],
        {},
        {
            repository: 'RentnerKev/RentnerMenu',
            packageName: '@rentnerkev/menu',
        },
        {
            repository: 'other/RentnerPDF',
            packageName: '@rentnerkev/pdf',
        },
        {
            repository: 'RentnerKev/RentnerPDF',
            packageName: '@rentnerkev/inputs',
        },
        {
            repository: 'RentnerKev/RentnerPDF\n',
            packageName: '@rentnerkev/pdf',
        },
    ])
        expect(validRepositoryPolicy(value)).toBe(false)
})
