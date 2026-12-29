// The check digits and lengths of IBANs and SEPA creditor identifiers.
import type { ReportMistake } from './Types/issue.types.ts'

/** The length of an IBAN by country, from the IBAN registry of SWIFT. */
const lengths =
    'AD24 AE23 AL28 AT20 AZ28 BA20 BE16 BG22 BH22 BI27 BR29 BY28 CH21 CR22 CY28 CZ24 DE22 DJ27 DK18 DO28 EE20 EG29 ES24 FI18 FK18 FO18 FR27 GB22 GE22 GI23 GL18 GR27 GT28 HN28 HR21 HU28 IE22 IL23 IQ23 IS26 IT27 JO30 KW30 KZ20 LB28 LC32 LI21 LT20 LU20 LV21 LY25 MC27 MD24 ME22 MK19 MN20 MR27 MT31 MU30 NI28 NL18 NO15 OM23 PK24 PL28 PS29 PT25 QA29 RO24 RS22 RU33 SA24 SC31 SD18 SE24 SI19 SK24 SM27 SO23 ST25 SV28 TL23 TN24 TR26 UA29 VA22 VG24 XK20 YE30'

/**
 * The length of a SEPA creditor identifier by country, as far as the overview
 * of the European Payments Council (EPC262-08, version 12.0) fixes it.
 */
const creditorIdLengths =
    'AT18 CH18 CY11 CZ12 DE18 DK19 EE20 ES16 FI15 FR13 GR12 HR18 HU16 IE13 IT23 LI18 LT16 LU26 LV18 MC13 MT17 NL19 NO16 PL17 PT13 SE17 SI15 SK18 SM23'

/** The countries of the European Economic Area with an IBAN. */
const eeaCountries =
    'AT BE BG CY CZ DE DK EE ES FI FR GR HR HU IE IS IT LI LT LU LV MT NL NO PL PT RO SE SI SK'

/** Whether the account of an IBAN in capital letters is in the EEA. */
export function isInEea(iban: string): boolean {
    return eeaCountries.includes(iban.slice(0, 2))
}

/** The length for the country at the start of `number`, if it is fixed. */
function lengthIn(list: string, number: string): number | undefined {
    const length = new RegExp(`${number.slice(0, 2)}(\\d+)`, 'u').exec(list)
    return length?.[1] === undefined ? undefined : Number(length[1])
}

/**
 * Whether the check digits after the country fit `rest`, what follows them:
 * the remainder modulo 97 is 1 (ISO 7064).
 */
function hasCheckDigits(start: string, rest: string): boolean {
    let remainder = 0
    for (const character of rest + start) {
        const value = Number.parseInt(character, 36)
        remainder = (remainder * (value > 9 ? 100 : 10) + value) % 97
    }
    return remainder === 1
}

/**
 * Whether a payment reference is a structured one (ISO 11649), such as
 * "RF18539007547034", without white space and in capital letters.
 */
export function isCreditorReference(reference: string): boolean {
    return (
        /^RF\d{2}[A-Z\d]{1,21}$/u.test(reference) &&
        hasCheckDigits(reference.slice(0, 4), reference.slice(4))
    )
}

/**
 * Reports an IBAN that nobody can pay to: one with another form, a wrong
 * length for its country or wrong check digits. `iban` has no white space.
 * The messages do not repeat it, since they may end up in a log.
 */
export function checkIban(
    iban: string,
    path: string,
    report: ReportMistake,
): void {
    const capital = iban.toUpperCase()
    if (!/^[A-Z]{2}\d{2}[A-Z\d]{1,30}$/u.test(capital)) {
        report(
            path,
            'Expected an IBAN: two letters for the country, two check digits and the account, such as "DE02 1203 0000 0000 2020 51"',
        )
        return
    }
    const length = lengthIn(lengths, capital)
    if (length !== undefined && length !== capital.length) {
        report(
            path,
            `Expected an IBAN of ${capital.slice(0, 2)} with ${length} characters, but it has ${capital.length}`,
        )
    } else if (!hasCheckDigits(capital.slice(0, 4), capital.slice(4))) {
        report(
            path,
            'The check digits do not fit this IBAN, so it has a typing error',
        )
    }
}

/**
 * Reports a SEPA creditor identifier with another form, a wrong length for
 * its country or wrong check digits. `id` has no white space.
 */
export function checkCreditorId(
    id: string,
    path: string,
    report: ReportMistake,
): void {
    const capital = id.toUpperCase()
    if (!/^[A-Z]{2}\d{2}[A-Z\d]{3}[A-Z\d]{1,28}$/u.test(capital)) {
        report(
            path,
            'Expected a SEPA creditor identifier: two letters for the country, two check digits, a business code such as ZZZ and the number, such as "DE98 ZZZ 09999999999"',
        )
        return
    }
    const length = lengthIn(creditorIdLengths, capital)
    if (length !== undefined && length !== capital.length) {
        report(
            path,
            `Expected a creditor identifier of ${capital.slice(0, 2)} with ${length} characters, but it has ${capital.length}`,
        )
        // The creditor can choose the business code, so nothing checks it.
    } else if (!hasCheckDigits(capital.slice(0, 4), capital.slice(7))) {
        report(
            path,
            'The check digits do not fit this creditor identifier, so it has a typing error',
        )
    }
}
