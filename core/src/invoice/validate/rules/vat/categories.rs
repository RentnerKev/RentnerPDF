//! The VAT categories with the parameters of their rules.

use crate::invoice::validate::scope::Cen;

/// The party identifiers that lines, allowances and charges of a category
/// need.
#[derive(Clone, Copy)]
pub(super) enum Parties {
    /// The seller's VAT identifier or tax registration identifier, or the
    /// tax representative's VAT identifier.
    Seller,
    /// The VAT identifier of the seller or of the tax representative.
    SellerVat,
    /// [`Parties::Seller`] and the buyer's VAT identifier or legal
    /// registration identifier.
    SellerAndBuyer,
    /// [`Parties::SellerVat`] and the buyer's VAT identifier.
    SellerVatAndBuyerVat,
    /// None of the VAT identifiers of the seller, the tax representative and
    /// the buyer.
    NoVat,
}

/// The VAT rate of the lines, allowances and charges of a category.
#[derive(Clone, Copy)]
pub(super) enum Rate {
    Positive,
    Zero,
    NonNegative,
    Absent,
}

/// The identifiers of the rules 01 to 10 of a category.
pub(super) type Ids = [&'static str; 10];

pub(super) struct Category {
    pub(super) code: &'static str,
    pub(super) ids: Ids,
    pub(super) parties: Parties,
    /// The rate in CII and in UBL.
    pub(super) rates: [Rate; 2],
    /// Breakdowns by rate with a computed tax amount (S, L and M); the
    /// others have one breakdown with a tax amount of zero.
    pub(super) rated: bool,
    /// The breakdown needs an exemption reason; else it must not have one.
    pub(super) exempt: bool,
}

macro_rules! ids {
    ($prefix:literal) => {
        [
            concat!($prefix, "01"),
            concat!($prefix, "02"),
            concat!($prefix, "03"),
            concat!($prefix, "04"),
            concat!($prefix, "05"),
            concat!($prefix, "06"),
            concat!($prefix, "07"),
            concat!($prefix, "08"),
            concat!($prefix, "09"),
            concat!($prefix, "10"),
        ]
    };
}

const IGIC: Ids = ids!("BR-IG-");
const IPSI: Ids = ids!("BR-IP-");
const IGIC_1_3_16: Ids = ids!("BR-AF-");
const IPSI_1_3_16: Ids = ids!("BR-AG-");

impl Category {
    /// The identifiers of the rules in a release of the artefacts.
    pub(super) fn ids(&'static self, cen: Cen, cii: bool) -> &'static Ids {
        match (self.code, cen) {
            ("L", Cen::V1_3_16) => &IGIC_1_3_16,
            ("M", Cen::V1_3_16) => &IPSI_1_3_16,
            // The CII artefacts 1.3.17 name the rules of the two categories
            // the other way round.
            ("L", Cen::V1_3_17) if cii => &IPSI,
            ("M", Cen::V1_3_17) if cii => &IGIC,
            _ => &self.ids,
        }
    }
}

pub(super) static CATEGORIES: [Category; 9] = [
    Category {
        code: "S",
        ids: ids!("BR-S-"),
        parties: Parties::Seller,
        rates: [Rate::Positive; 2],
        rated: true,
        exempt: false,
    },
    Category {
        code: "Z",
        ids: ids!("BR-Z-"),
        parties: Parties::Seller,
        rates: [Rate::Zero; 2],
        rated: false,
        exempt: false,
    },
    Category {
        code: "E",
        ids: ids!("BR-E-"),
        parties: Parties::Seller,
        rates: [Rate::Zero; 2],
        rated: false,
        exempt: true,
    },
    Category {
        code: "AE",
        ids: ids!("BR-AE-"),
        parties: Parties::SellerAndBuyer,
        rates: [Rate::Zero; 2],
        rated: false,
        exempt: true,
    },
    Category {
        code: "K",
        ids: ids!("BR-IC-"),
        parties: Parties::SellerVatAndBuyerVat,
        rates: [Rate::Zero; 2],
        rated: false,
        exempt: true,
    },
    Category {
        code: "G",
        ids: ids!("BR-G-"),
        parties: Parties::SellerVat,
        rates: [Rate::Zero; 2],
        rated: false,
        exempt: true,
    },
    Category {
        code: "O",
        ids: ids!("BR-O-"),
        parties: Parties::NoVat,
        rates: [Rate::Absent; 2],
        rated: false,
        exempt: true,
    },
    // The CII rules want a positive IGIC rate, the UBL rules accept 0.
    Category {
        code: "L",
        ids: IGIC,
        parties: Parties::Seller,
        rates: [Rate::Positive, Rate::NonNegative],
        rated: true,
        exempt: false,
    },
    Category {
        code: "M",
        ids: IPSI,
        parties: Parties::Seller,
        rates: [Rate::NonNegative; 2],
        rated: true,
        exempt: false,
    },
];
