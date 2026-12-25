// The German language of the viewer. An application imports it and passes it
// in; without that, no bundle has it.
import { germanInvoiceTerms } from '../../../invoice/german-terms.ts'
import type {
    PdfViewerLanguage,
    PdfViewerTexts,
} from './Types/viewer-language.types.ts'

function countPages(count: number) {
    return count === 1 ? '1 Seite' : `${count} Seiten`
}

function countWarnings(count: number) {
    return count === 1 ? '1 Warnung' : `${count.toLocaleString('de')} Warnungen`
}

/** The numbers of pages as in a sentence: "1, 2 und 4". */
function listed(pages: readonly number[]) {
    return pages.join(', ').replace(/, (\d+)$/, ' und $1')
}

/**
 * The viewer in German, for its `language`. Replace single texts in a copy,
 * such as `{ ...viewerGerman, searchButtonText: 'Finden' }`, and pass
 * `locale: 'de-CH'` in one for the numbers and dates of Switzerland. Names by
 * code need a copy as well: `units: { ...viewerGerman.units, HUR: 'Std.' }`.
 */
export const viewerGerman: PdfViewerTexts & Required<PdfViewerLanguage> = {
    locale: 'de',
    ...germanInvoiceTerms,

    title: 'PDF-Anzeige',
    previewTitle: 'PDF-Vorschau',
    viewport: 'PDF-Seiten',
    page: (page) => `Seite ${page}`,
    goToPage: (page) => `Zu Seite ${page} gehen`,
    percent: (percent) => `${percent}\u00a0%`,

    opening: 'PDF wird geöffnet\u00a0…',
    progress: 'Ladefortschritt der PDF-Datei',
    openFailed: 'Die PDF-Datei konnte nicht geöffnet werden.',
    noPages: 'Diese PDF-Datei enthält keine Seiten.',
    pageLoading: 'PDF wird dargestellt\u00a0…',
    pageFailed: (page) => `Seite ${page} konnte nicht dargestellt werden.`,
    passwordForm: 'Passwortgeschützte PDF-Datei',
    passwordInput: 'Passwort der PDF-Datei',
    passwordIncorrect: 'Das Passwort ist falsch. Bitte erneut versuchen.',
    passwordButton: 'PDF entsperren',

    toolbar: 'PDF-Symbolleiste',
    navigation: 'Seitennavigation',
    previousPageButton: 'Vorherige Seite',
    nextPageButton: 'Nächste Seite',
    pageInput: 'Seitenzahl',
    pageCount: (count) => `von ${count || '–'}`,
    zoom: 'Zoom',
    zoomOutButton: 'Verkleinern',
    zoomInButton: 'Vergrößern',
    zoomLevel: 'Zoomstufe',
    tools: 'PDF-Werkzeuge',
    sidebarButton: 'Seitenleiste ein- oder ausblenden',
    sidebarButtonText: 'Seitenleiste',
    searchButton: 'PDF durchsuchen',
    searchButtonText: 'Suchen',
    rotateButton: 'Im Uhrzeigersinn drehen',
    rotateButtonText: 'Drehen',
    downloadButton: 'PDF herunterladen',
    downloadButtonText: 'Herunterladen',
    printButton: 'PDF drucken',
    printButtonText: 'Drucken',
    printFrame: 'PDF-Druckvorschau',
    fullscreenButton: 'Vollbild öffnen',
    fullscreenButtonText: 'Vollbild',
    exitFullscreenButton: 'Vollbild beenden',
    exitFullscreenButtonText: 'Vollbild beenden',
    pageModeSelect: 'Seitenlayout',
    singlePage: 'Einzelseite',
    pageSpread: 'Doppelseite',
    themeSelect: 'Farbschema',
    themeAuto: 'Automatisch',
    themeLight: 'Hell',
    themeDark: 'Dunkel',

    searchBar: 'PDF-Suche',
    searchInput: 'Im Dokument suchen',
    previousMatchButton: 'Vorheriger Treffer',
    nextMatchButton: 'Nächster Treffer',
    closeSearchButton: 'Suche schließen',
    matchCount: (match, count) => `${match} von ${count}`,
    noMatches: 'Keine Treffer',
    searching: 'Suche läuft\u00a0…',
    searchPartial: '(unvollständig)',

    sidebar: 'PDF-Seitenleiste',
    sidebarTabs: 'Ansicht der Seitenleiste',
    thumbnailsTab: 'Miniaturen',
    outlineTab: 'Gliederung',
    commentsTab: 'Kommentare',
    exportTab: 'Export',
    invoiceTab: 'Rechnung',
    thumbnailList: 'Miniaturansichten der Seiten',
    outlineList: 'PDF-Gliederung',
    expandOutline: (title) => `${title} aufklappen`,
    collapseOutline: (title) => `${title} zuklappen`,
    outlineLoading: 'Gliederung wird geladen\u00a0…',
    outlineFailed: 'Die Gliederung konnte nicht geladen werden.',
    noOutline: 'Diese PDF-Datei hat keine Gliederung.',

    pageElements: (page) => `Elemente auf Seite ${page}`,
    pageElement: 'Element',

    exportEncrypted:
        'Die Seiten einer verschlüsselten PDF-Datei können nicht exportiert werden.',
    exportControls: 'Ausgewählte Seiten',
    selectPagesButton: 'Alle Seiten auswählen',
    selectPagesButtonText: 'Alle',
    clearPagesButton: 'Auswahl aufheben',
    clearPagesButtonText: 'Keine',
    movePagesUpButton: 'Ausgewählte Seiten nach oben verschieben',
    movePagesDownButton: 'Ausgewählte Seiten nach unten verschieben',
    rotatePagesButton: 'Ausgewählte Seiten im Uhrzeigersinn drehen',
    pageList: 'Seiten für den Export',
    turnedPage: (page, degrees) => `Seite ${page}, um ${degrees}° gedreht`,
    exportPagesButton: 'Alle Seiten exportieren',
    exportSelectedPages: (count) => `${countPages(count)} exportieren`,
    mergeFiles: (count) => `${count} PDFs zusammenführen`,
    pagesSelected: (selected, count) =>
        `${selected} von ${countPages(count)} ausgewählt`,
    noPagesSelected: 'Keine Seiten ausgewählt',
    pageMoved: (page, place) => `Seite ${page} steht jetzt an Stelle ${place}`,
    pagesMovedUp: (count) => `${count} Seiten nach oben verschoben`,
    pagesMovedDown: (count) => `${count} Seiten nach unten verschoben`,
    pageTurned: (page, degrees) => `Seite ${page} ist um ${degrees}° gedreht`,
    pagesTurned: (count) => `${count} Seiten um 90° gedreht`,
    exportFailed: 'Die Seiten konnten nicht exportiert werden.',
    mergeTooLarge: 'Die PDFs sind zu groß, um sie zusammenzuführen.',
    mergeDamaged: (name) =>
        `${name} ist beschädigt oder verschlüsselt und kann nicht zusammengeführt werden.`,
    mergeList: 'PDFs zum Zusammenführen',
    thisDocument: 'Dieses Dokument',
    moveFileUpButton: (name) => `${name} nach oben verschieben`,
    moveFileDownButton: (name) => `${name} nach unten verschieben`,
    removeFileButton: (name) => `${name} entfernen`,
    addFilesInput: 'Weitere PDFs',
    addFilesButton: 'PDFs hinzufügen',
    fileAdded: (name) => `${name} hinzugefügt`,
    filesAdded: (count) => `${count} PDFs hinzugefügt`,
    fileMoved: (name, place) => `${name} steht jetzt an Stelle ${place}`,
    fileRemoved: (name) => `${name} entfernt`,

    annotationControls: 'Zur Seite hinzufügen',
    highlightButton: 'Ausgewählten Text markieren',
    highlightButtonText: 'Markieren',
    commentButton: 'Kommentar hinzufügen',
    commentButtonText: 'Kommentar',
    annotationList: 'Markierungen und Kommentare',
    annotationCount: (count) => `${count} in der heruntergeladenen PDF-Datei`,
    noAnnotations: 'Noch keine Markierungen oder Kommentare',
    highlightLink: (page) => `Markierung, Seite ${page}`,
    commentLink: (page) => `Kommentar, Seite ${page}`,
    removeHighlight: (page) => `Markierung auf Seite ${page} entfernen`,
    removeComment: (page) => `Kommentar auf Seite ${page} entfernen`,
    commentInput: (page) => `Kommentar auf Seite ${page}`,
    commentPlaceholder: 'Kommentar schreiben',
    pageComment: (text) => `Kommentar: ${text}`,
    emptyComment: 'Kommentar: noch kein Text',
    highlightAdded: (pages) =>
        `Text auf ${pages.length === 1 ? 'Seite' : 'den Seiten'} ${listed(pages)} markiert`,
    commentAdded: (page) => `Kommentar auf Seite ${page} hinzugefügt`,
    highlightRemoved: (page) => `Markierung auf Seite ${page} entfernt`,
    commentRemoved: (page) => `Kommentar auf Seite ${page} entfernt`,
    selectText: 'Zuerst Text auf einer Seite auswählen oder danach suchen',
    placeComment: 'Auf einer Seite die Stelle für den Kommentar anklicken',

    invoicePanel: 'Rechnungsdaten',
    invoiceLoading: 'Rechnungsdaten werden gelesen\u00a0…',
    invoiceAbsent: 'Diese PDF-Datei enthält keine Rechnungsdaten.',
    invoiceUnsupported:
        'Diese Art von Rechnungsdaten kann nicht angezeigt werden.',
    invoiceDamaged: 'Die Rechnungsdaten dieser PDF-Datei sind beschädigt.',
    invoiceFailed: 'Die Rechnungsdaten konnten nicht gelesen werden.',
    invoiceEncoding: (encoding) =>
        `Die Rechnungsdaten verwenden die Zeichenkodierung ${encoding}, die nicht unterstützt wird.`,
    xmlLoading: 'XML-Datei wird gelesen\u00a0…',
    xmlUnsupported:
        'Diese XML-Datei enthält keine Rechnung, die angezeigt werden kann.',
    xmlDamaged: 'Diese XML-Datei ist beschädigt.',
    xmlFailed: 'Die XML-Datei konnte nicht gelesen werden.',
    xmlEncoding: (encoding) =>
        `Diese XML-Datei verwendet die Zeichenkodierung ${encoding}, die nicht unterstützt wird.`,
    originalValuesButton: 'Originalwerte anzeigen',
    downloadInvoiceButton: 'XML herunterladen',
    downloadInvoicePdfButton: 'PDF herunterladen',
    downloadInvoiceReportButton: 'Bericht herunterladen',
    downloadInvoiceAttachmentButton: (name) => `${name} herunterladen`,
    attachmentName: 'Anhang',
    attachmentDamaged:
        'Der Inhalt dieser Datei ist beschädigt und kann nicht gespeichert werden.',

    comparison: 'Vergleich mit den Seiten',
    comparisonNote:
        'Eine heuristische Suche nach diesen Werten im Text der Seiten. Sie kann einen Wert übersehen oder an der falschen Stelle finden und ersetzt keine Prüfung der Rechnung.',
    comparisonReading: 'Der Text der Seiten wird gelesen\u00a0…',
    comparisonFailed: 'Der Text der Seiten konnte nicht gelesen werden.',
    statusMatch: 'Stimmt überein',
    statusDifferent: 'Weicht ab',
    statusMissing: 'Nicht gefunden',
    statusUnclear: 'Nicht vergleichbar',
    matchingValues: (count) => `${count} übereinstimmend`,
    differentValues: (count) => `${count} abweichend`,
    missingValues: (count) => `${count} nicht gefunden`,
    unclearValues: (count) => `${count} nicht vergleichbar`,
    valueOnPage: (label, page) => `${label} auf Seite ${page}`,
    and: 'und',
    quoted: (value) => `„${value}“`,
    otherValues: (values, pages) =>
        pages === 1
            ? `Die Seite zeigt ${values}.`
            : `Die Seiten zeigen ${values}.`,
    valueAndOthers: (values) =>
        `Die Seiten zeigen den Wert und ${values} unter derselben Bezeichnung.`,
    ambiguousValues: (values) =>
        `Die Seiten zeigen ${values}, was sich auf mehrere Arten lesen lässt.`,
    noNumber: 'Die Rechnungsdaten enthalten hier keine Dezimalzahl.',
    noDate: 'Die Rechnungsdaten enthalten hier kein Datum des Kalenders.',
    noPageText:
        'Die Seiten haben keinen Text zum Vergleichen, wie bei einem Scan.',
    shortValue:
        'Der Wert ist zu kurz, um ihn ohne eine Bezeichnung daneben zu suchen.',
    notFoundWithoutText: (pages) =>
        `Der Wert ist nicht zu finden. ${pages.length === 1 ? `Seite ${pages[0]} hat` : `Die Seiten ${listed(pages)} haben`} keinen Text zum Vergleichen.`,

    validation: 'Prüfung',
    validationNote:
        'Eine technische Prüfung der XML-Daten nach den Regeln der EN 16931 und bei einer XRechnung auch nach denen der XRechnung 3.0.2. Sie ist keine rechtliche oder steuerliche Beurteilung der Rechnung.',
    validating: 'Die Rechnung wird geprüft\u00a0…',
    validationFailed: 'Die Rechnung konnte nicht geprüft werden.',
    validationUnreadable: 'Die Prüfung konnte die XML-Daten nicht lesen.',
    valid: 'Gültig: keine Fehler oder Warnungen.',
    validWithWarnings: (warnings) => `Gültig mit ${countWarnings(warnings)}.`,
    invalid: (errors, warnings) =>
        `Ungültig: ${errors.toLocaleString('de')} Fehler${warnings > 0 ? `, ${countWarnings(warnings)}` : ''}.`,
    notValidatable: (profile) =>
        `Nicht prüfbar. Das Profil ${profile} entspricht nicht der EN 16931, daher gelten ihre Regeln nicht.`,
    rules: 'Regeln',
    unknownProfile: 'Unbekannt',
    notChecked: 'Nicht geprüft',
    uncheckedParts: {
        'profile-schema':
            'Der Aufbau wurde mit dem vollständigen CII-Schema geprüft, nicht mit dem engeren Schema des Factur-X-Profils.',
        'extended-rules':
            'Daten des Profils EXTENDED, die über die EN 16931 hinausgehen, wurden nur mit dem CII-Schema geprüft, nicht nach den Regeln des Profils EXTENDED.',
        'xrechnung-extension':
            'Die Regeln der Extension der XRechnung (BR-DEX) wurden nicht geprüft.',
        'xrechnung-cvd':
            'Die Regeln der XRechnung zur Clean Vehicles Directive (BR-DE-CVD) wurden nicht geprüft.',
        'unknown-specification':
            'Die Spezifikationskennung ist unbekannt: Geprüft wurden nur die Regeln der EN 16931.',
        'newer-elements':
            'Diese Elemente neuerer CII-Versionen als D16B wurden nicht geprüft',
        'unused-elements':
            'Zu Elementen, die die EN 16931 nicht verwendet, gibt es keine Warnungen (UBL-CR und die Warnungen von CII-SR).',
    },
    findingsTruncated:
        'Die Prüfung hat mehr als die 1.000 Meldungen ergeben, die hier stehen.',
    errors: 'Fehler',
    warnings: 'Warnungen',
    findingPosition: (line, column) => `Zeile ${line}, Spalte ${column}`,
    findingInSection: (rule, section) => `${rule} im Abschnitt ${section}`,

    parties: 'Beteiligte',
    sellerName: 'Name des Verkäufers',
    buyerName: 'Name des Käufers',
    sellerVatId: 'USt-IdNr. des Verkäufers',
    buyerVatId: 'USt-IdNr. des Käufers',
    taxRepresentativeVatId: 'USt-IdNr. des Steuerbevollmächtigten',
    item: 'Artikel',
    units: {
        C62: { one: 'Einheit', other: 'Einheiten' },
        H87: 'Stück',
        EA: 'Stück',
        XPP: 'Stück',
        SET: { one: 'Set', other: 'Sets' },
        PR: 'Paar',
        LS: { one: 'Pauschale', other: 'Pauschalen' },
        SEC: { one: 'Sekunde', other: 'Sekunden' },
        MIN: { one: 'Minute', other: 'Minuten' },
        HUR: { one: 'Stunde', other: 'Stunden' },
        DAY: { one: 'Tag', other: 'Tage' },
        WEE: { one: 'Woche', other: 'Wochen' },
        MON: { one: 'Monat', other: 'Monate' },
        ANN: { one: 'Jahr', other: 'Jahre' },
        GRM: 'Gramm',
        KGM: 'Kilogramm',
        TNE: { one: 'Tonne', other: 'Tonnen' },
        MMT: 'Millimeter',
        CMT: 'Zentimeter',
        MTR: 'Meter',
        KMT: 'Kilometer',
        MTK: 'Quadratmeter',
        MTQ: 'Kubikmeter',
        MLT: 'Milliliter',
        LTR: 'Liter',
        KWH: { one: 'Kilowattstunde', other: 'Kilowattstunden' },
        P1: 'Prozent',
    },
    chargeKind: 'Art',
    reason: 'Grund',
    basis: 'Berechnung',
    percentageOf: 'von',
    amount: 'Betrag',
    taxBreakdown: 'Umsatzsteueraufschlüsselung',
    taxCategory: 'Kategorie',
    rate: 'Satz',
    taxableAmount: 'Steuerbasis',
    taxAmount: 'Steuerbetrag',
    taxRate: 'Umsatzsteuersatz',
    taxableAmountAt: (rate) => `Steuerbasis bei ${rate}`,
    taxAmountAt: (rate) => `Steuerbetrag bei ${rate}`,
    totals: 'Gesamtsummen',
    payment: 'Zahlung',
    paymentTerms: 'Zahlungsbedingungen',
    paymentMeansType: 'Art',
    bic: 'BIC',
    iban: 'IBAN',
    notes: 'Bemerkungen',
}
