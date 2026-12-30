// `propertyNames` lists exactly the properties of every component: a new prop
// that is missing there would give a warning.
import type { ReactNode } from 'react'
import type { propertyNames } from '../../components/property-names.ts'
import type * as Props from '../../components/Types/props.types.ts'
import type { InvoiceDocumentProps } from '../../invoice/Types/invoice-document.types.ts'
import type * as InvoiceProps from '../../invoice/Types/presentation.types.ts'

type Words<Text extends string> = Text extends `${infer Word} ${infer Rest}`
    ? Word | Words<Rest>
    : Exclude<Text, ''>
type Names<Component extends keyof typeof propertyNames> = Words<
    (typeof propertyNames)[Component]
>
/** The names of all members of a union, without `children`. */
type KeysOf<P> = P extends unknown ? Exclude<keyof P, 'children'> : never
type Same<A, B> = [A] extends [B] ? ([B] extends [A] ? true : false) : false

interface ComponentProps {
    Document: Props.DocumentProps<ReactNode>
    Page: Props.PageProps<ReactNode>
    Header: Props.HeaderProps<ReactNode>
    Footer: Props.FooterProps<ReactNode>
    View: Props.ViewProps<ReactNode>
    List: Props.ListProps<ReactNode>
    ListItem: Props.ListItemProps<ReactNode>
    Text: Props.TextProps<ReactNode>
    Image: Props.ImageProps
    Svg: Props.SvgProps
    QrCode: Props.QrCodeProps
    TextField: Props.TextFieldProps
    CheckboxField: Props.CheckboxFieldProps
    RadioField: Props.RadioFieldProps
    SelectField: Props.SelectFieldProps
    ListField: Props.ListFieldProps
    ButtonField: Props.ButtonFieldProps<unknown>
    Link: Props.LinkProps<ReactNode>
    Anchor: Props.AnchorProps
    PageBreak: Props.PageBreakProps
    Keep: Props.KeepProps<ReactNode>
    Table: Props.TableProps<ReactNode> | Props.DataTableProps<object, ReactNode>
    Row: Props.RowProps<ReactNode>
    Cell: Props.CellProps<ReactNode>
    PageNumber: Props.PageNumberProps
    PageReference: Props.PageReferenceProps
    TotalPages: Props.TotalPagesProps
    Marker: Props.MarkerProps
    Note: Props.NoteProps<ReactNode>
    TocEntry: Props.TocEntryProps
    InvoiceDocument: InvoiceDocumentProps<ReactNode>
    InvoiceTitle: InvoiceProps.InvoiceComponentProps
    InvoiceParty: InvoiceProps.InvoicePartyProps
    InvoiceReferences: InvoiceProps.InvoiceComponentProps
    InvoiceLines: InvoiceProps.InvoiceTableProps
    InvoiceTotals: InvoiceProps.InvoiceTotalsProps
    InvoicePaymentTerms: InvoiceProps.InvoicePaymentTermsProps
    InvoicePaymentCode: InvoiceProps.InvoiceComponentProps
    InvoiceNotes: InvoiceProps.InvoiceComponentProps
    InvoiceAmount: InvoiceProps.InvoiceAmountProps
    InvoiceDate: InvoiceProps.InvoiceDateProps
}

// An error here names the component whose list differs from its props.
export const complete: {
    [Component in keyof typeof propertyNames]: Same<
        Names<Component>,
        KeysOf<ComponentProps[Component]>
    > extends true
        ? true
        : | Exclude<Names<Component>, KeysOf<ComponentProps[Component]>>
          | Exclude<KeysOf<ComponentProps[Component]>, Names<Component>>
} = {
    Document: true,
    Page: true,
    Header: true,
    Footer: true,
    View: true,
    List: true,
    ListItem: true,
    Text: true,
    Image: true,
    Svg: true,
    QrCode: true,
    TextField: true,
    CheckboxField: true,
    RadioField: true,
    SelectField: true,
    ListField: true,
    ButtonField: true,
    Link: true,
    Anchor: true,
    PageBreak: true,
    Keep: true,
    Table: true,
    Row: true,
    Cell: true,
    PageNumber: true,
    PageReference: true,
    TotalPages: true,
    Marker: true,
    Note: true,
    TocEntry: true,
    InvoiceDocument: true,
    InvoiceTitle: true,
    InvoiceParty: true,
    InvoiceReferences: true,
    InvoiceLines: true,
    InvoiceTotals: true,
    InvoicePaymentTerms: true,
    InvoicePaymentCode: true,
    InvoiceNotes: true,
    InvoiceAmount: true,
    InvoiceDate: true,
}
