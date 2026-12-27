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
 * @experimental UN/ECE unit of measure. The editor completes the common codes;
 * every other code of the list works too.
 */
export type InvoiceUnitCode = CommonUnitCode | (string & {})
