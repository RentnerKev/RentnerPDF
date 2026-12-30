//! Writes what belongs to the whole document and puts the file together.

use std::sync::Arc;

use super::{Section, Serializer};
use crate::hash::stable_hash_base64;
use crate::pdf::configure::{PdfVersion, ValidationError, ValidationReport, Validators};
use crate::pdf::embed::{AssociationKind, EmbeddedFile, MimeType};
use crate::pdf::error::{Error, Result};
use crate::pdf::metadata::writer::{Namespace, XmpWriter};
use crate::pdf::page::PageLabelContainer;
use crate::pdf::text::StandardFont;
use crate::pdf::writer::{Chunk, Finish, Limits, Name, Pdf, Ref, Str, TextStr};

/// The objects of the catalog that are written before it.
struct CatalogParts {
    output_intents: Option<Ref>,
    page_labels: Option<Ref>,
    outline: Option<Ref>,
    forms: Option<Ref>,
    xmp_schema: Option<Ref>,
}

impl Serializer {
    /// Writes the CID and Type 3 fonts of the fonts that were drawn with. An unreadable font
    /// fails the document.
    fn serialize_fonts(&mut self) -> Result<()> {
        for container in std::mem::take(&mut self.fonts) {
            let container = container.borrow();
            for font in container.type3_mapper().fonts() {
                let reference = self.register_font_identifier(font.identifier());
                font.serialize(self, reference);
            }
            let cid_font = container.cid_font();
            if !cid_font.is_empty() {
                let reference = self.register_font_identifier(cid_font.identifier());
                cid_font.serialize(self, reference)?;
            }
        }
        for font in StandardFont::ALL {
            let Some(&reference) = self.standard_font_refs.get(&font) else {
                continue;
            };
            // PDF 2.0 dropped the standard fonts, which a file need not embed.
            if self.settings.pdf_version() >= PdfVersion::Pdf20 {
                return Err(Error::StandardFont(font));
            }
            let mut chunk = self.new_chunk();
            let mut writer = chunk.type1_font(reference);
            writer.base_font(Name(font.base_font().as_bytes()));
            if let Some(encoding) = font.encoding() {
                writer.encoding_predefined(Name(encoding.as_bytes()));
            }
            writer.finish();
            self.chunk(Section::Fonts).extend(&chunk);
        }
        Ok(())
    }

    /// Writes the output intent for PDF/A.
    fn serialize_destination_profiles(&mut self) -> Option<Ref> {
        let subtype = self.settings.validators().output_intent()?;
        let root = self.new_ref();
        let intent = self.new_ref();
        let profile = self.settings.pdf_version().rgb_icc();
        let info = format!(
            "sRGB v{}.{}",
            profile.metadata().major,
            profile.metadata().minor
        );
        let profile_ref = self.register(profile);
        let mut chunk = self.new_chunk();
        let mut output_intent = chunk
            .indirect(intent)
            .start::<crate::pdf::writer::writers::OutputIntent>();
        output_intent
            .dest_output_profile(profile_ref)
            .subtype(subtype)
            .output_condition_identifier(TextStr("Custom"))
            .output_condition(TextStr("sRGB"))
            .registry_name(TextStr(""))
            .info(TextStr(&info));
        output_intent.finish();
        let mut array = chunk.indirect(root).array();
        array.item(intent);
        array.finish();
        self.chunk(Section::DestinationProfiles).extend(&chunk);
        Some(root)
    }

    fn serialize_page_label_tree(&mut self) -> Option<Ref> {
        let labels: Vec<_> = self
            .page_infos
            .iter()
            .map(|page| page.page_label.clone())
            .collect();
        let container = PageLabelContainer::new(&labels)?;
        let root = self.new_ref();
        container.serialize(self, root);
        Some(root)
    }

    fn serialize_pages(&mut self) -> Result<()> {
        let pages = std::mem::take(&mut self.pages);
        for page in pages {
            page.serialize(self)?;
        }
        Ok(())
    }

    fn serialize_outline(&mut self) -> Option<Ref> {
        match self.outline.take() {
            Some(outline) => {
                let root = self.new_ref();
                outline.serialize(self, root);
                Some(root)
            }
            None => {
                self.register_validation_error(ValidationError::MissingDocumentOutline);
                None
            }
        }
    }

    /// Writes the RELAX NG schema of the custom XMP properties as an associated file if the
    /// validators recommend it.
    fn serialize_xmp_schema(&mut self) -> Option<Ref> {
        const PATH: &str = "xmp-metadata.rng";
        let metadata = self.metadata.as_ref()?;
        if !self.settings.validators().recommends_xmp_relax_ng_schema()
            || metadata.custom_xmp_properties.is_empty()
            // The schema is only recommended, so a file that the user embedded under the same
            // name takes precedence.
            || self.embedded_files.contains_key(PATH)
        {
            return None;
        }
        let file = EmbeddedFile {
            path: PATH.to_string(),
            mime_type: MimeType::new("application/xml"),
            description: Some("RELAX NG schema of the XMP metadata".to_string()),
            association_kind: AssociationKind::Schema,
            data: metadata.relax_ng_schema().into_bytes().into(),
            modification_date: metadata.creation_date,
            compress: None,
            location: None,
        };
        self.embed_file(file);
        self.embedded_files.get(PATH).copied()
    }

    fn serialize_page_tree(&mut self) {
        let root = self.page_tree_ref;
        let kids: Vec<Ref> = self.page_infos.iter().map(|info| info.reference).collect();
        let count = i32::try_from(kids.len()).unwrap_or(i32::MAX);
        let mut chunk = self.new_chunk();
        chunk.pages(root).count(count).kids(kids);
        self.chunk(Section::PageTree).extend(&chunk);
    }

    /// Finishes the document. With `relaxed`, validation errors do not fail the call.
    pub(crate) fn finish(mut self, relaxed: bool) -> Result<(Vec<u8>, ValidationReport)> {
        // The order matters where an object is taken out of the serializer: nothing that is
        // written afterwards may depend on it.
        let output_intents = self.serialize_destination_profiles();
        let page_labels = self.serialize_page_label_tree();
        let outline = self.serialize_outline();
        self.serialize_pages()?;
        self.serialize_page_tree();
        // The forms register the fonts of their default appearances, so the fonts follow.
        let forms = self.serialize_forms();
        self.serialize_fonts()?;
        let embedded = std::mem::take(&mut self.embedded).serialize(&mut self);
        self.serialize_xyz_destinations();
        // The tags are written after the pages, because writing the pages decides the objects
        // of the annotations that the parent tree refers to.
        self.serialize_tag_tree()?;
        let xmp_schema = self.serialize_xmp_schema();

        let parts = CatalogParts {
            output_intents,
            page_labels,
            outline,
            forms,
            xmp_schema,
        };
        let pdf = self.assemble(embedded, parts)?;
        let version_limit = self.check_version_limits();
        let mut errors = std::mem::take(&mut self.errors);
        // A pair is reported once.
        let mut seen = Vec::new();
        errors.retain(|error| {
            if seen.contains(error) {
                false
            } else {
                seen.push(error.clone());
                true
            }
        });
        if let Some(error) = self.embed_errors.into_iter().next() {
            return Err(error);
        }
        if let Some(error) = self.image_errors.into_iter().next() {
            return Err(error);
        }
        if let Some(message) = self.misuse {
            return Err(Error::Usage(message));
        }
        if !relaxed && !errors.is_empty() {
            return Err(Error::Validation(errors));
        }
        if let Some(error) = version_limit {
            return Err(Error::Limit(error));
        }
        Ok((pdf, errors))
    }

    /// Numbers all objects in file order and writes the file.
    fn assemble(&mut self, embedded: Vec<Chunk>, parts: CatalogParts) -> Result<Vec<u8>> {
        let chunks = std::mem::take(&mut self.chunks);
        let (before, after) = chunks.split_at(Section::BEFORE_EMBEDDED.min(chunks.len()));
        let ordered: Vec<&Chunk> = before.iter().chain(&embedded).chain(after).collect();

        let initial_len = usize::try_from(self.next_ref.get()).unwrap_or(0).max(1);
        let mut remapper: Vec<Option<Ref>> = vec![None; initial_len];
        let mut next = Ref::new(1);
        let mut chunks_len = 0;
        for chunk in &ordered {
            for object in chunk.refs() {
                let index = usize::try_from(object.get()).unwrap_or(0);
                if index >= remapper.len() {
                    remapper.resize(index + 1, None);
                }
                remapper[index] = Some(next.bump());
            }
            chunks_len += chunk.file_len();
        }
        let map = |old: Ref| {
            usize::try_from(old.get())
                .ok()
                .and_then(|index| remapper.get(index).copied().flatten())
                .unwrap_or(old)
        };

        let capacity = chunks_len + chunks_len / 10 + 200;
        let buffer = self.buffers.take(capacity);
        let mut pdf = Pdf::with_settings_and_buffer(self.chunk_settings, buffer);
        let settings = Arc::clone(&self.settings);
        let version = settings.pdf_version();
        version.set_version(&mut pdf);
        for chunk in &ordered {
            chunk.renumber_into(&mut pdf, map);
        }

        let metadata = self.metadata.take();
        if metadata
            .as_ref()
            .is_none_or(|metadata| metadata.title.is_none())
        {
            self.register_validation_error(ValidationError::NoDocumentTitle);
        }
        if let Some(metadata) = &metadata {
            metadata.serialize_document_info(&mut next, &mut pdf, settings.configuration);
        }

        let instance_id = stable_hash_base64(pdf.as_bytes());
        let document_id = match &metadata {
            Some(metadata) if metadata.title.is_some() && metadata.authors.is_some() => {
                stable_hash_base64(&(version.as_str(), &metadata.title, &metadata.authors))
            }
            _ => instance_id.clone(),
        };

        let mut xmp = XmpWriter::new(settings.pretty);
        if let Some(metadata) = &metadata {
            metadata
                .serialize_xmp_metadata(&mut xmp, self, &instance_id)
                .map_err(Error::Xmp)?;
        }
        pdf.set_file_id((
            document_id.as_bytes().to_vec(),
            instance_id.as_bytes().to_vec(),
        ));

        let named_destinations = std::mem::take(&mut self.named_destinations);
        let embedded_files = std::mem::take(&mut self.embedded_files);
        let struct_tree_root = self.struct_tree_root;

        let metadata_ref = settings.xmp_metadata.then(|| next.bump());
        let catalog_ref = next.bump();
        let validators = settings.validators();
        let mut catalog = pdf.catalog(catalog_ref);
        catalog.pages(map(self.page_tree_ref));
        if let Some(reference) = metadata_ref {
            catalog.metadata(reference);
        }
        if let Some(forms) = parts.forms {
            catalog.pair(Name(b"AcroForm"), map(forms));
        }
        if let Some(labels) = parts.page_labels {
            catalog.pair(Name(b"PageLabels"), map(labels));
        }
        if let Some(intents) = parts.output_intents {
            catalog.pair(Name(b"OutputIntents"), map(intents));
        }
        match metadata
            .as_ref()
            .and_then(|metadata| metadata.language.as_ref())
        {
            Some(lang) => {
                catalog.lang(TextStr(lang));
            }
            None => self.register_validation_error(ValidationError::NoDocumentLanguage),
        }
        if let Some(root) = struct_tree_root {
            catalog.pair(Name(b"StructTreeRoot"), map(root));
            let mut mark_info = catalog.mark_info();
            mark_info.marked(true);
            if version >= PdfVersion::Pdf16 && version < PdfVersion::Pdf20 {
                // Required by PDF/UA.
                mark_info.suspects(false);
            }
            mark_info.finish();
        }

        if validators.requires_display_doc_title() {
            catalog.viewer_preferences().display_doc_title(true);
        }
        if let Some(outline) = parts.outline {
            catalog.outlines(map(outline));
        }
        if let Some(view) = &self.opening_view {
            view.write(&mut catalog, &self.page_infos, map);
            if view.print {
                self.register_validation_error(ValidationError::OpensPrintDialog);
            }
        }

        let write_embedded_files =
            !embedded_files.is_empty() || validators.requires_embedded_files_when_empty();
        if !named_destinations.is_empty() || write_embedded_files {
            let mut names = catalog.names();
            if !named_destinations.is_empty() {
                let mut tree = names.destinations();
                let mut entries = tree.names();
                let mut sorted: Vec<_> = named_destinations.into_iter().collect();
                sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
                for (name, (reference, _)) in sorted {
                    entries.insert(Str(name.as_bytes()), map(reference));
                }
                entries.finish();
                tree.finish();
            }
            if write_embedded_files {
                let mut tree = names.embedded_files();
                let mut entries = tree.names();
                for (name, reference) in &embedded_files {
                    entries.insert(Str(name.as_bytes()), map(*reference));
                }
            }
        }
        if !embedded_files.is_empty() && settings.supports_associated_files() {
            let mut files = catalog.insert(Name(b"AF")).array();
            for reference in embedded_files.values() {
                files.item(map(*reference)).finish();
            }
        }
        catalog.finish();

        // The validation errors are final now.
        let conforming = self.seal_validation(pdf.limits().clone(), next);
        if let Some(reference) = metadata_ref {
            let extension_schemas = metadata
                .as_ref()
                .map(|metadata| metadata.extension_schemas(conforming))
                .unwrap_or_default();
            conforming.write_xmp(&mut xmp, extension_schemas);
            xmp.element("NPages", Namespace::XMP_PAGED)
                .value(self.page_infos.len());
            xmp.element("format", Namespace::DUBLIN_CORE)
                .value("application/pdf");
            xmp.element("InstanceID", Namespace::XMP_MEDIA)
                .value(&instance_id);
            xmp.element("DocumentID", Namespace::XMP_MEDIA)
                .value(&document_id);
            xmp.element("RenditionClass", Namespace::XMP_MEDIA)
                .value("proof");
            xmp.element("PDFVersion", Namespace::ADOBE_PDF)
                .value(version.number());

            let packet = xmp.finish();
            let mut stream = pdf.stream(reference, packet.as_bytes());
            stream
                .pair(Name(b"Type"), Name(b"Metadata"))
                .pair(Name(b"Subtype"), Name(b"XML"));
            if let Some(schema) = parts.xmp_schema {
                stream.insert(Name(b"AF")).array().item(map(schema));
            }
            stream.finish();
        }
        Ok(pdf.finish())
    }

    /// Checks the implementation limits and returns the conforming validators.
    fn seal_validation(&mut self, limits: Limits, next_ref: Ref) -> Validators {
        self.register_limits(&limits);
        self.check_validator_limits(next_ref);
        self.conforming_validators()
    }
}
