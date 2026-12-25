import type { Syntax } from './Types/tables.types.ts'

/** The syntaxes of electronic invoices, each with its schema files. */
export const syntaxes: readonly Syntax[] = [
    {
        module: 'cii',
        title: 'CII D16B (the subset of the XRechnung configuration)',
        files: ['resources/cii/16b/xsd/CrossIndustryInvoice_100pD16B.xsd'],
        roots: [
            [
                'ROOT',
                '{urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100}CrossIndustryInvoice',
            ],
        ],
        namespaces: [
            [
                'rsm',
                'urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100',
            ],
            [
                'ram',
                'urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100',
            ],
            [
                'udt',
                'urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100',
            ],
            [
                'qdt',
                'urn:un:unece:uncefact:data:standard:QualifiedDataType:100',
            ],
        ],
    },
    {
        module: 'ubl',
        title: 'UBL 2.1 Invoice and CreditNote',
        files: [
            'resources/ubl/2.1/xsd/maindoc/UBL-Invoice-2.1.xsd',
            'resources/ubl/2.1/xsd/maindoc/UBL-CreditNote-2.1.xsd',
        ],
        roots: [
            [
                'INVOICE',
                '{urn:oasis:names:specification:ubl:schema:xsd:Invoice-2}Invoice',
            ],
            [
                'CREDIT_NOTE',
                '{urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2}CreditNote',
            ],
        ],
        namespaces: [
            [
                'cac',
                'urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2',
            ],
            [
                'cbc',
                'urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2',
            ],
            [
                'ext',
                'urn:oasis:names:specification:ubl:schema:xsd:CommonExtensionComponents-2',
            ],
        ],
    },
]
