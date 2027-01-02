/** An engine without dictionaries that can get them. */
export interface DictionaryHost {
    /**
     * The slots whose dictionaries the last run missed, one bit each. They
     * count once: a run that fails before it starts has missed none.
     */
    readonly takeMissing: () => number
    /** Loads the file for a slot and hands it to the engine. */
    readonly supply: (slot: number) => Promise<void>
}

/** Gives the result of `run`, which can run again once a dictionary is there. */
export type DictionaryRunner = <T>(run: () => T) => Promise<T>
