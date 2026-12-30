import type { optionNames } from '../option-names.ts'

/** What takes options, as warnings name it. */
export type OptionTaker = keyof typeof optionNames
