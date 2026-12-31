const BOX = 'className style dataset'
const TARGET = `${BOX} id bookmark marker role`
const TEXT = `${TARGET} alt lang dir`
const VIEW = `${TEXT} start background`
const PLAIN = `${BOX} id bookmark marker lang dir`
const FIELD = `${PLAIN} name label`
const INPUT = `${FIELD} hideLabel classNames required readOnly`
const DOCUMENT =
    'title author subject keywords lang dir hyphenation creator creationDate modificationDate xmp standard tagged debugLayout initialView attachments'
const INVOICE_TABLE = 'className cellClassName'

/**
 * The properties of every component besides `children`, as short strings for
 * browser bundles. `tests/types/property-names.ts` compares them with the
 * types of the props.
 */
export const propertyNames = {
    Document: `${DOCUMENT} formFields facturX eInvoice`,
    Page: 'className style background size orientation letterhead numbering mirrorMargins header footer first odd even last',
    Header: `${VIEW} on`,
    Footer: `${VIEW} on`,
    View: VIEW,
    List: `${PLAIN} background start ordered`,
    ListItem: `${PLAIN} background`,
    Text: TEXT,
    Image: `${TARGET} alt src`,
    Svg: `${TARGET} alt src`,
    QrCode: `${TARGET} alt value errorCorrection quietZone`,
    TextField: `${INPUT} value multiline rows password maxLength`,
    CheckboxField: `${INPUT} checked`,
    RadioField: `${INPUT} value checked groupLabel options`,
    SelectField: `${INPUT} options value editable`,
    ListField: `${INPUT} options values multiple rows`,
    ButtonField: `${FIELD} action url`,
    Link: `${VIEW} href src`,
    Anchor: 'id bookmark',
    PageBreak: '',
    Keep: `${VIEW} withNext`,
    Table: `${TARGET} lang dir columns data cellClassName rowClassName headerClassName repeatHeader repeatFooter splitRows totals runningTotals`,
    Row: `${BOX} background header footer before`,
    Cell: `${BOX} background colSpan rowSpan value role scope lang dir`,
    PageNumber: 'format',
    PageReference: 'target format',
    TotalPages: 'scope format',
    Marker: 'name select',
    Note: 'title color date',
    TocEntry: `${VIEW} label target format`,
    InvoiceDocument: `${DOCUMENT} invoice profile letterhead logo intro outro className classNames`,
    InvoiceTitle: 'className',
    InvoiceParty: 'className party heading',
    InvoiceReferences: 'className',
    InvoiceLines: INVOICE_TABLE,
    InvoiceTotals: `${INVOICE_TABLE} allRows`,
    InvoicePaymentTerms: 'className fullDebitedIban',
    InvoicePaymentCode: 'className',
    InvoiceNotes: 'className',
    InvoiceAmount: 'className field',
    InvoiceDate: 'className field',
} as const
