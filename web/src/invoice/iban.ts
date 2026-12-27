import type { ReportMistake } from './Types/issue.types.ts'

/** The length of an IBAN by country, from the IBAN registry of SWIFT. */
const lengths =
    'AD24 AE23 AL28 AT20 AZ28 BA20 BE16 BG22 BH22 BI27 BR29 BY28 CH21 CR22 CY28 CZ24 DE22 DJ27 DK18 DO28 EE20 EG29 ES24 FI18 FK18 FO18 FR27 GB22 GE22 GI23 GL18 GR27 GT28 HN28 HR21 HU28 IE22 IL23 IQ23 IS26 IT27 JO30 KW30 KZ20 LB28 LC32 LI21 LT20 LU20 LV21 LY25 MC27 MD24 ME22 MK19 MN20 MR27 MT31 MU30 NI28 NL18 NO15 OM23 PK24 PL28 PS29 PT25 QA29 RO24 RS22 RU33 SA24 SC31 SD18 SE24 SI19 SK24 SM27 SO23 ST25 SV28 TL23 TN24 TR26 UA29 VA22 VG24 XK20 YE30'

/** Whether the check digits fit: the remainder modulo 97 is 1 (ISO 7064). */
function hasCheckDigits(iban: string): boolean {
    let remainder = 0
    for (const character of iban.slice(4) + iban.slice(0, 4)) {
        const value = Number.parseInt(character, 36)
        remainder = (remainder * (value > 9 ? 100 : 10) + value) % 97
    }
    return remainder === 1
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
    const country = capital.slice(0, 2)
    const length = new RegExp(`${country}(\\d+)`, 'u').exec(lengths)?.[1]
    if (length !== undefined && Number(length) !== capital.length) {
        report(
            path,
            `Expected an IBAN of ${country} with ${length} characters, but it has ${capital.length}`,
        )
    } else if (!hasCheckDigits(capital)) {
        report(
            path,
            'The check digits do not fit this IBAN, so it has a typing error',
        )
    }
}
