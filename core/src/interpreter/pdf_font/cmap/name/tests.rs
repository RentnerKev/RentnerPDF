use super::CMapName;

/// The predefined CMaps of ISO 32000-2, table 116, and the CID to Unicode mappings.
const PREDEFINED: &str = "GB-EUC-H GB-EUC-V GBpc-EUC-H GBpc-EUC-V GBK-EUC-H GBK-EUC-V \
        GBKp-EUC-H GBKp-EUC-V GBK2K-H GBK2K-V UniGB-UCS2-H UniGB-UCS2-V UniGB-UTF16-H \
        UniGB-UTF16-V B5pc-H B5pc-V HKscs-B5-H HKscs-B5-V ETen-B5-H ETen-B5-V ETenms-B5-H \
        ETenms-B5-V CNS-EUC-H CNS-EUC-V UniCNS-UCS2-H UniCNS-UCS2-V UniCNS-UTF16-H \
        UniCNS-UTF16-V 83pv-RKSJ-H 90ms-RKSJ-H 90ms-RKSJ-V 90msp-RKSJ-H 90msp-RKSJ-V \
        90pv-RKSJ-H Add-RKSJ-H Add-RKSJ-V EUC-H EUC-V Ext-RKSJ-H Ext-RKSJ-V H V UniJIS-UCS2-H \
        UniJIS-UCS2-V UniJIS-UCS2-HW-H UniJIS-UCS2-HW-V UniJIS-UTF16-H UniJIS-UTF16-V \
        KSC-EUC-H KSC-EUC-V KSCms-UHC-H KSCms-UHC-V KSCms-UHC-HW-H KSCms-UHC-HW-V \
        KSCpc-EUC-H UniKS-UCS2-H UniKS-UCS2-V UniKS-UTF16-H UniKS-UTF16-V Identity-H \
        Identity-V Adobe-GB1-UCS2 Adobe-CNS1-UCS2 Adobe-Japan1-UCS2 Adobe-Korea1-UCS2";

#[test]
fn predefined_names_are_distinct_and_keep_their_spelling() {
    let mut seen = Vec::new();
    for name in PREDEFINED.split_whitespace() {
        let parsed = CMapName::from_bytes(name.as_bytes());
        assert!(!matches!(parsed, CMapName::Custom(_)), "{name}");
        assert_eq!(parsed.as_bytes(), name.as_bytes());
        assert!(!seen.contains(&parsed), "{name}");
        seen.push(parsed);
    }
    // Names are case-sensitive, and others stay as they are.
    for name in ["identity-h", "Identity-H ", "", "Own-Map"] {
        let parsed = CMapName::from_bytes(name.as_bytes());
        assert_eq!(parsed, CMapName::Custom(name.as_bytes()));
        assert_eq!(parsed.as_bytes(), name.as_bytes());
    }
}
