//! RDF/XML serialization for RentnerPDF's XMP metadata.

use std::borrow::Cow;
use std::collections::BTreeMap;

use xmlwriter::{Indent, Options, XmlWriter};

const PACKET_START: &str = "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>";
const PACKET_END: &str = "<?xpacket end=\"r\"?>";

#[derive(Clone, Copy)]
pub(crate) struct Namespace<'a> {
    prefix: &'a str,
    url: &'a str,
    name: &'a str,
}

macro_rules! namespaces {
    ($($id:ident: $prefix:literal, $url:literal, $name:literal;)*) => {
        impl Namespace<'static> {
            $(pub(crate) const $id: Self = Self { prefix: $prefix, url: $url, name: $name };)*
            pub(crate) const PREDEFINED: &'static [Self] = &[$(Self::$id),*];
        }
    };
}

namespaces! {
    RDF: "rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#", "RDF";
    DUBLIN_CORE: "dc", "http://purl.org/dc/elements/1.1/", "Dublin Core";
    XMP: "xmp", "http://ns.adobe.com/xap/1.0/", "XMP";
    XMP_RIGHTS: "xmpRights", "http://ns.adobe.com/xap/1.0/rights/", "XMP Rights";
    RESOURCE_REF: "stRef", "http://ns.adobe.com/xap/1.0/sType/ResourceRef#", "XMP Resource Reference";
    RESOURCE_EVENT: "stEvt", "http://ns.adobe.com/xap/1.0/sType/ResourceEvent#", "XMP Resource Event";
    XMP_VERSION: "stVer", "http://ns.adobe.com/xap/1.0/sType/Version#", "XMP Version";
    XMP_JOB: "stJob", "http://ns.adobe.com/xap/1.0/sType/Job#", "XMP Job";
    XMP_JOB_MANAGEMENT: "xmpBJ", "http://ns.adobe.com/xap/1.0/bj/", "XMP Job Management";
    XMP_COLORANT: "xmpG", "http://ns.adobe.com/xap/1.0/g/", "XMP Colorant";
    XMP_FONT: "stFnt", "http://ns.adobe.com/xap/1.0/sType/Font#", "XMP Font";
    XMP_DIMENSIONS: "stDim", "http://ns.adobe.com/xap/1.0/sType/Dimensions#", "XMP Dimensions";
    XMP_MEDIA: "xmpMM", "http://ns.adobe.com/xap/1.0/mm/", "XMP Media Management";
    XMP_PAGED: "xmpTPg", "http://ns.adobe.com/xap/1.0/t/pg/", "XMP Paged Text";
    XMP_DYNAMIC_MEDIA: "xmpDM", "http://ns.adobe.com/xmp/1.0/DynamicMedia/", "XMP Dynamic Media";
    XMP_IMAGE: "xmpGImg", "http://ns.adobe.com/xap/1.0/g/img/", "XMP Image";
    XMP_IDENTIFIER: "xmpidq", "http://ns.adobe.com/xmp/Identifier/qual/1.0/", "XMP Identifier Qualifier";
    ADOBE_PDF: "pdf", "http://ns.adobe.com/pdf/1.3/", "Adobe PDF";
    PDF_A_ID: "pdfaid", "http://www.aiim.org/pdfa/ns/id/", "PDF/A Identification";
    PDF_UA_ID: "pdfuaid", "http://www.aiim.org/pdfua/ns/id/", "PDF/UA Identification";
    PDF_X_ID: "pdfxid", "http://www.npes.org/pdfx/ns/id/", "PDF/X Identification";
    PDF_A_EXTENSION: "pdfaExtension", "http://www.aiim.org/pdfa/ns/extension/", "PDF/A Extension schema container";
    PDF_A_SCHEMA: "pdfaSchema", "http://www.aiim.org/pdfa/ns/schema#", "PDF/A Schema container";
    PDF_A_PROPERTY: "pdfaProperty", "http://www.aiim.org/pdfa/ns/property#", "PDF/A Property";
    PDF_A_TYPE: "pdfaType", "http://www.aiim.org/pdfa/ns/type#", "PDF/A Type";
    PDF_A_FIELD: "pdfaField", "http://www.aiim.org/pdfa/ns/field#", "PDF/A Field";
}

impl<'a> Namespace<'a> {
    pub(crate) fn custom(prefix: &'a str, url: &'a str) -> Self {
        Self {
            prefix,
            url,
            name: prefix,
        }
    }

    pub(crate) fn prefix(self) -> &'a str {
        self.prefix
    }

    pub(crate) fn url(self) -> &'a str {
        self.url
    }

    pub(crate) fn name(self) -> &'a str {
        self.name
    }
}

pub(crate) struct XmpWriter {
    properties: Vec<Node>,
    pretty: bool,
}

impl XmpWriter {
    pub(crate) fn new(pretty: bool) -> Self {
        Self {
            properties: Vec::new(),
            pretty,
        }
    }

    pub(crate) fn element(&mut self, name: &str, namespace: Namespace<'_>) -> Element<'_> {
        add_property(&mut self.properties, name, namespace)
    }

    pub(crate) fn finish(self) -> String {
        let newline = if self.pretty { "\n" } else { "" };
        let mut xml = XmlWriter::new(Options {
            use_single_quote: false,
            indent: if self.pretty {
                Indent::Spaces(2)
            } else {
                Indent::None
            },
            attributes_indent: Indent::None,
        });
        xml.start_element("x:xmpmeta");
        xml.write_attribute("xmlns:x", "adobe:ns:meta/");
        xml.write_attribute("x:xmptk", "RentnerPDF");
        xml.start_element("rdf:RDF");
        xml.write_attribute("xmlns:rdf", Namespace::RDF.url());
        xml.start_element("rdf:Description");
        xml.write_attribute("rdf:about", "");

        let mut namespaces = BTreeMap::new();
        for element in &self.properties {
            element.collect_namespaces(&mut namespaces);
        }
        for (prefix, uri) in namespaces {
            if prefix != Namespace::RDF.prefix() {
                xml.write_attribute(&format!("xmlns:{prefix}"), &escape(uri, true));
            }
        }
        for element in &self.properties {
            element.write(&mut xml);
        }

        // XMLWriter closes the remaining wrappers when finishing the document.
        format!(
            "{PACKET_START}{newline}{}{newline}{PACKET_END}",
            xml.end_document()
        )
    }
}

#[derive(Default)]
struct Node {
    name: String,
    uri: Option<String>,
    attributes: Vec<(&'static str, String)>,
    text: Option<String>,
    children: Vec<Node>,
}

impl Node {
    fn collect_namespaces<'a>(&'a self, list: &mut BTreeMap<&'a str, &'a str>) {
        if let (Some((prefix, _)), Some(uri)) = (self.name.split_once(':'), &self.uri) {
            list.insert(prefix, uri);
        }
        for child in &self.children {
            child.collect_namespaces(list);
        }
    }

    fn write(&self, xml: &mut XmlWriter) {
        xml.start_element(&self.name);
        for (name, value) in &self.attributes {
            xml.write_attribute(name, &escape(value, true));
        }
        if let Some(value) = &self.text {
            xml.write_text(&escape(value, false));
        }
        for child in &self.children {
            child.write(xml);
        }
        xml.end_element();
    }
}

fn add_property<'a>(
    properties: &'a mut Vec<Node>,
    name: &str,
    namespace: Namespace<'_>,
) -> Element<'a> {
    let index = properties.len();
    properties.push(Node {
        name: format!("{}:{name}", namespace.prefix()),
        uri: Some(namespace.url().to_owned()),
        ..Node::default()
    });
    Element(&mut properties[index])
}

pub(crate) struct Element<'a>(&'a mut Node);

impl<'a> Element<'a> {
    pub(crate) fn value(self, value: impl ToString) {
        self.0.text = Some(value.to_string());
    }

    pub(crate) fn uri(self, value: &str) {
        self.0.attributes.push(("rdf:resource", value.to_owned()));
    }

    pub(crate) fn obj(self) -> Struct<'a> {
        self.0
            .attributes
            .push(("rdf:parseType", "Resource".to_owned()));
        Struct(self.0)
    }

    pub(crate) fn array(self, kind: RdfCollectionType) -> Array<'a> {
        let node = add_property(&mut self.0.children, kind.name(), Namespace::RDF).0;
        Array(node)
    }

    pub(crate) fn language_alternative<'s>(
        self,
        items: impl IntoIterator<Item = (Option<&'s str>, &'s str)>,
    ) {
        let mut array = self.array(RdfCollectionType::Alt);
        for (lang, value) in items {
            let item = array.element();
            item.0
                .attributes
                .push(("xml:lang", lang.unwrap_or("x-default").to_owned()));
            item.value(value);
        }
    }
}

pub(crate) enum RdfCollectionType {
    Seq,
    Bag,
    Alt,
}

impl RdfCollectionType {
    fn name(self) -> &'static str {
        match self {
            Self::Seq => "Seq",
            Self::Bag => "Bag",
            Self::Alt => "Alt",
        }
    }
}

pub(crate) struct Array<'a>(&'a mut Node);

impl Array<'_> {
    pub(crate) fn element(&mut self) -> Element<'_> {
        add_property(&mut self.0.children, "li", Namespace::RDF)
    }
}

pub(crate) struct Struct<'a>(&'a mut Node);

impl Struct<'_> {
    pub(crate) fn element(&mut self, name: &str, namespace: Namespace<'_>) -> Element<'_> {
        add_property(&mut self.0.children, name, namespace)
    }
}

fn escape(value: &str, attribute: bool) -> Cow<'_, str> {
    fn replacement(char: char, attribute: bool) -> Option<&'static str> {
        match char {
            '&' => Some("&amp;"),
            '<' => Some("&lt;"),
            '>' => Some("&gt;"),
            '"' if attribute => Some("&quot;"),
            '\t' if attribute => Some("&#x9;"),
            '\n' if attribute => Some("&#xA;"),
            '\r' => Some("&#xD;"),
            '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {
                Some("\u{fffd}")
            }
            _ => None,
        }
    }

    let Some((first, _)) = value
        .char_indices()
        .find(|&(_, c)| replacement(c, attribute).is_some())
    else {
        return Cow::Borrowed(value);
    };

    let mut escaped = String::with_capacity(value.len());
    escaped.push_str(&value[..first]);
    for c in value[first..].chars() {
        if let Some(entity) = replacement(c, attribute) {
            escaped.push_str(entity);
        } else {
            escaped.push(c);
        }
    }
    Cow::Owned(escaped)
}
