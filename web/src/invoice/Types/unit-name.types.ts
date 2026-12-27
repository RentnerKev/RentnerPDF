/**
 * The name of a unit beside a quantity: one name, or one for each plural form
 * of the language as `Intl.PluralRules` tells them apart. `other` stands in
 * for a form that has none.
 */
export type UnitName =
    | string
    | (Readonly<
          Partial<Record<'zero' | 'one' | 'two' | 'few' | 'many', string>>
      > & { readonly other: string })
