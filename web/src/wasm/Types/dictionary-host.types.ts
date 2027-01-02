/** An engine without dictionaries that can get them. */
export interface DictionaryHost {
    /** The slots whose dictionaries the last run missed, one bit each. */
    readonly missing: () => number
    /** Loads the file for a slot and hands it to the engine. */
    readonly supply: (slot: number) => Promise<void>
}
