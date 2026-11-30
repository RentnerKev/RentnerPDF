/** Formats integer cents as `1.234,56 €` (user-land formatting in element tables). */
export function formatCents(cents: number): string {
    const sign = cents < 0 ? '-' : ''
    const absolute = Math.abs(cents)
    const euros = String(Math.floor(absolute / 100)).replace(
        /\B(?=(\d{3})+(?!\d))/g,
        '.',
    )
    return `${sign}${euros},${String(absolute % 100).padStart(2, '0')} €`
}
