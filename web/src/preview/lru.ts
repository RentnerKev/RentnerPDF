/** Keeps the most recently used values up to a total weight. */
export class LruCache<T> {
    readonly #entries = new Map<string, { value: T; weight: number }>()
    readonly #maxWeight: number
    /** Entries that stay however heavy they are. */
    readonly #minEntries: number
    readonly #onEvict: ((value: T) => void) | undefined
    #weight = 0

    constructor(
        maxWeight: number,
        minEntries: number,
        onEvict?: (value: T) => void,
    ) {
        this.#maxWeight = maxWeight
        this.#minEntries = minEntries
        this.#onEvict = onEvict
    }

    get size(): number {
        return this.#entries.size
    }

    get weight(): number {
        return this.#weight
    }

    get(key: string): T | undefined {
        const entry = this.#entries.get(key)
        if (entry === undefined) return undefined
        this.#entries.delete(key)
        this.#entries.set(key, entry)
        return entry.value
    }

    set(key: string, value: T, weight: number): void {
        this.delete(key)
        this.#entries.set(key, { value, weight })
        this.#weight += weight
        for (const oldest of this.#entries.keys()) {
            if (
                this.#weight <= this.#maxWeight ||
                this.#entries.size <= this.#minEntries
            )
                break
            const { value: evicted } = this.#entries.get(oldest)!
            this.delete(oldest)
            this.#onEvict?.(evicted)
        }
    }

    delete(key: string): void {
        const entry = this.#entries.get(key)
        if (entry === undefined) return
        this.#entries.delete(key)
        this.#weight -= entry.weight
    }

    clear(): void {
        this.#entries.clear()
        this.#weight = 0
    }

    /** The newest entries first, without using them. */
    latest(count: number): [key: string, value: T][] {
        return [...this.#entries]
            .slice(Math.max(0, this.#entries.size - count))
            .toReversed()
            .map(([key, { value }]) => [key, value])
    }
}
