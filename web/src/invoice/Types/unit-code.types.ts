/**
 * The codes of UN/ECE Recommendation 20, and the piece of Recommendation 21,
 * that invoices commonly use. `unitNames` has the name of each.
 */
export type CommonUnitCode =
    | 'C62'
    | 'H87'
    | 'EA'
    | 'XPP'
    | 'SET'
    | 'PR'
    | 'LS'
    | 'SEC'
    | 'MIN'
    | 'HUR'
    | 'DAY'
    | 'WEE'
    | 'MON'
    | 'ANN'
    | 'GRM'
    | 'KGM'
    | 'TNE'
    | 'MMT'
    | 'CMT'
    | 'MTR'
    | 'KMT'
    | 'MTK'
    | 'MTQ'
    | 'MLT'
    | 'LTR'
    | 'KWH'
    | 'P1'

/**
 * @experimental The common units in plain words. Other units have a code, see
 * `unitCode`.
 */
export type InvoiceUnit =
    | 'unit'
    | 'piece'
    | 'set'
    | 'pair'
    | 'lump-sum'
    | 'second'
    | 'minute'
    | 'hour'
    | 'day'
    | 'week'
    | 'month'
    | 'year'
    | 'g'
    | 'kg'
    | 't'
    | 'mm'
    | 'cm'
    | 'm'
    | 'km'
    | 'm2'
    | 'm3'
    | 'ml'
    | 'l'
    | 'kWh'
    | 'percent'

/**
 * @experimental UN/ECE unit of measure. The editor completes the common codes;
 * every other code of the list works too.
 */
export type InvoiceUnitCode = CommonUnitCode | (string & {})
