/** Deterministic data so every process and runtime sees identical input. */

export interface Random {
    next(): number
    int(min: number, max: number): number
    pick<T>(values: readonly T[]): T
    chance(probability: number): boolean
}

/** mulberry32: small, fast and good enough for synthetic test data. */
export function createRandom(seed: number): Random {
    let state = seed >>> 0
    const next = (): number => {
        state = (state + 0x6d2b79f5) >>> 0
        let value = state
        value = Math.imul(value ^ (value >>> 15), value | 1)
        value ^= value + Math.imul(value ^ (value >>> 7), value | 61)
        return ((value ^ (value >>> 14)) >>> 0) / 4294967296
    }
    return {
        next,
        int: (min, max) => min + Math.floor(next() * (max - min + 1)),
        pick: (values) => values[Math.floor(next() * values.length)]!,
        chance: (probability) => next() < probability,
    }
}

/** German business vocabulary; some words need non-ASCII UTF-8. */
const words = [
    'Rechnung',
    'Lieferung',
    'Position',
    'Artikel',
    'Wartung',
    'Lizenz',
    'Hardware',
    'Montage',
    'Beratung',
    'Größe',
    'Übertrag',
    'Gebühr',
    'Prüfung',
    'Schulung',
    'Service',
    'Netzwerk',
    'Firewall',
    'Server',
    'Arbeitsplatz',
    'Monitor',
    'Kabel',
    'Telefonanlage',
    'Einrichtung',
    'Fahrtkosten',
    'Pauschale',
    'Material',
    'Stunden',
    'Support',
    'Backup',
    'Migration',
    'Straße',
    'für',
] as const

export function sentence(random: Random, min: number, max: number): string {
    const count = random.int(min, max)
    let result = random.pick(words)
    for (let index = 1; index < count; index++) {
        result += ` ${random.pick(words).toLowerCase()}`
    }
    return result
}

/** Tailwind-style class strings; real documents repeat a small set. */
export const classNames = [
    'flex flex-col gap-2',
    'text-sm text-gray-700',
    'text-xs text-gray-500',
    'font-semibold text-gray-900',
    'p-4 border-b border-gray-200',
    'grid grid-cols-3 gap-4',
    'text-right tabular-nums',
    'mt-6 mb-2 text-lg font-bold',
    'flex justify-between items-center',
    'leading-relaxed',
    'px-2 py-1 rounded bg-gray-50',
    'break-inside-avoid',
] as const

export function isoDate(random: Random): string {
    const month = String(random.int(1, 12)).padStart(2, '0')
    const day = String(random.int(1, 28)).padStart(2, '0')
    return `2026-${month}-${day}`
}
