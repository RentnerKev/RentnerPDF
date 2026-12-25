import { Text } from '@rentnerkev/pdf'

export function Total({ amount }: { readonly amount: number }) {
    return <Text className="mt-4">Total: {amount} EUR</Text>
}
