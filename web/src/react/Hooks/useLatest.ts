import { useLayoutEffect, useRef, type RefObject } from 'react'

/** The value of the last committed render, for callbacks that stay the same. */
export function useLatest<Value>(value: Value): RefObject<Value> {
    const latest = useRef(value)
    useLayoutEffect(() => {
        latest.current = value
    }, [value])
    return latest
}
