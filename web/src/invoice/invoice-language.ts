/** The language of an invoice for a buyer in a country, if nobody sets one. */
export function languageOfCountry(countryCode: unknown): 'de' | 'en' {
    return countryCode === 'DE' || countryCode === 'AT' || countryCode === 'LI'
        ? 'de'
        : 'en'
}
