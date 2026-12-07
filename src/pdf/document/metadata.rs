//! Defines the [PdfMetadata] struct, a collection of all the metadata tags in a [PdfDocument].

use crate::bindgen::FPDF_DOCUMENT;
use crate::pdfium::PdfiumLibraryBindingsAccessor;
use crate::utils::mem::create_byte_buffer;
use crate::utils::utf16le::get_string_from_pdfium_utf16le_bytes;
use std::marker::PhantomData;
use std::os::raw::c_void;
use std::slice::Iter;

#[cfg(doc)]
use crate::pdf::document::PdfDocument;

/// Valid metadata tag types in a [PdfDocument].
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum PdfDocumentMetadataTagType {
    Title,
    Author,
    Subject,
    Keywords,
    Creator,
    Producer,
    CreationDate,
    ModificationDate,
}

/// Result of reading a custom Info entry with a caller-supplied byte limit.
#[derive(Debug, Clone, PartialEq)]
pub enum PdfMetadataValue {
    Value(String),
    TooLarge,
    Invalid,
}

/// A single metadata tag in a [PdfDocument].
#[derive(Debug, Clone, PartialEq)]
pub struct PdfDocumentMetadataTag {
    tag: PdfDocumentMetadataTagType,
    value: String,
}

impl PdfDocumentMetadataTag {
    #[inline]
    pub(crate) fn new(tag: PdfDocumentMetadataTagType, value: String) -> Self {
        PdfDocumentMetadataTag { tag, value }
    }

    /// Returns the type of this metadata tag.
    #[inline]
    pub fn tag_type(&self) -> PdfDocumentMetadataTagType {
        self.tag
    }

    /// Returns the value of this metadata tag.
    #[inline]
    pub fn value(&self) -> &str {
        self.value.as_str()
    }
}

/// A collection of all the metadata tags in a [PdfDocument].
pub struct PdfMetadata<'a> {
    document_handle: FPDF_DOCUMENT,
    tags: Vec<PdfDocumentMetadataTag>,
    lifetime: PhantomData<&'a FPDF_DOCUMENT>,
}

impl<'a> PdfMetadata<'a> {
    pub(crate) fn from_pdfium(document_handle: FPDF_DOCUMENT) -> Self {
        let mut result = PdfMetadata {
            document_handle,
            tags: vec![],
            lifetime: PhantomData,
        };

        if let Some(tag) = result.get(PdfDocumentMetadataTagType::Title) {
            result.tags.push(tag);
        }

        if let Some(tag) = result.get(PdfDocumentMetadataTagType::Author) {
            result.tags.push(tag);
        }

        if let Some(tag) = result.get(PdfDocumentMetadataTagType::Subject) {
            result.tags.push(tag);
        }

        if let Some(tag) = result.get(PdfDocumentMetadataTagType::Keywords) {
            result.tags.push(tag);
        }

        if let Some(tag) = result.get(PdfDocumentMetadataTagType::Creator) {
            result.tags.push(tag);
        }

        if let Some(tag) = result.get(PdfDocumentMetadataTagType::Producer) {
            result.tags.push(tag);
        }

        if let Some(tag) = result.get(PdfDocumentMetadataTagType::CreationDate) {
            result.tags.push(tag);
        }

        if let Some(tag) = result.get(PdfDocumentMetadataTagType::ModificationDate) {
            result.tags.push(tag);
        }

        result
    }

    /// Returns the number of metadata tags in this [PdfMetadata] collection.
    #[inline]
    pub fn len(&self) -> usize {
        self.tags.len()
    }

    /// Returns true if this [PdfMetadata] collection is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns one metadata tag from this [PdfMetadata] collection, if it is defined.
    pub fn get(&self, tag: PdfDocumentMetadataTagType) -> Option<PdfDocumentMetadataTag> {
        let result = match tag {
            PdfDocumentMetadataTagType::Title => self.get_raw_metadata_tag("Title"),
            PdfDocumentMetadataTagType::Author => self.get_raw_metadata_tag("Author"),
            PdfDocumentMetadataTagType::Subject => self.get_raw_metadata_tag("Subject"),
            PdfDocumentMetadataTagType::Keywords => self.get_raw_metadata_tag("Keywords"),
            PdfDocumentMetadataTagType::Creator => self.get_raw_metadata_tag("Creator"),
            PdfDocumentMetadataTagType::Producer => self.get_raw_metadata_tag("Producer"),
            PdfDocumentMetadataTagType::CreationDate => self.get_raw_metadata_tag("CreationDate"),
            PdfDocumentMetadataTagType::ModificationDate => {
                self.get_raw_metadata_tag("ModificationDate")
            }
        };

        result.map(|value| PdfDocumentMetadataTag::new(tag, value))
    }

    #[inline]
    /// Reads an arbitrary key from the current document's Info dictionary.
    /// `max_bytes` limits the UTF-16LE buffer, including the trailing NUL.
    /// PDFium represents absent and empty values as an empty string. The UTF-16 read
    /// buffer never exceeds `max_bytes`; UTF-8 output may require more bytes.
    pub fn get_custom(&self, tag: &str, max_bytes: usize) -> PdfMetadataValue {
        if tag.as_bytes().contains(&0) {
            return PdfMetadataValue::Invalid;
        }
        let length = unsafe {
            self.bindings()
                .FPDF_GetMetaText(self.document_handle, tag, std::ptr::null_mut(), 0)
        };
        if length == 0 {
            return PdfMetadataValue::Value(String::new());
        }
        let size = match usize::try_from(length) {
            Ok(size) if size <= max_bytes => size,
            _ => return PdfMetadataValue::TooLarge,
        };
        if size < 2 || size % 2 != 0 {
            return PdfMetadataValue::Invalid;
        }
        let mut buffer = Vec::new();
        if buffer.try_reserve_exact(size).is_err() {
            return PdfMetadataValue::Invalid;
        }
        buffer.resize(size, 0);
        let actual = unsafe {
            self.bindings().FPDF_GetMetaText(
                self.document_handle,
                tag,
                buffer.as_mut_ptr().cast(),
                length,
            )
        };
        if actual != length || buffer[size - 2..] != [0, 0] {
            return PdfMetadataValue::Invalid;
        }
        if size == 2 {
            return PdfMetadataValue::Value(String::new());
        }
        match get_string_from_pdfium_utf16le_bytes(buffer) {
            Some(value) => PdfMetadataValue::Value(value),
            None => PdfMetadataValue::Invalid,
        }
    }

    fn get_raw_metadata_tag(&self, tag: &str) -> Option<String> {
        // Retrieving the tag text from Pdfium is a two-step operation. First, we call
        // FPDF_GetMetaText() with a null buffer; this will retrieve the length of
        // the metadata text in bytes. If the length is zero, then there is no such tag.

        // If the length is non-zero, then we reserve a byte buffer of the given
        // length and call FPDF_GetMetaText() again with a pointer to the buffer;
        // this will write the metadata text to the buffer in UTF16-LE format.

        let buffer_length = unsafe {
            self.bindings()
                .FPDF_GetMetaText(self.document_handle, tag, std::ptr::null_mut(), 0)
        };

        if buffer_length == 0 {
            // The tag is not present.

            return None;
        }

        let mut buffer = create_byte_buffer(buffer_length as usize);

        let result = unsafe {
            self.bindings().FPDF_GetMetaText(
                self.document_handle,
                tag,
                buffer.as_mut_ptr() as *mut c_void,
                buffer_length,
            )
        };

        assert_eq!(result, buffer_length);

        get_string_from_pdfium_utf16le_bytes(buffer)
    }

    /// Returns an iterator over all the tags in this [PdfMetadata] collection.
    #[inline]
    pub fn iter(&self) -> Iter<'_, PdfDocumentMetadataTag> {
        self.tags.iter()
    }
}

#[cfg(test)]
mod custom_metadata_tests {
    use super::PdfMetadataValue;

    #[test]
    fn current_info_values_respect_byte_limit() {
        let pdfium = crate::utils::test::test_bind_to_pdfium();
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
            "<< /Custom (true) /Empty () /Unicode <FEFF4E2D6587> /Long (false) /Expanded <FEFF4E2D65876D4B8BD5> >>",
        ];
        let mut pdf = String::from("%PDF-1.7\n");
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", i + 1, object));
        }
        let xref = pdf.len();
        pdf.push_str("xref\n0 4\n0000000000 65535 f \n");
        for offset in offsets {
            pdf.push_str(&format!("{offset:010} 00000 n \n"));
        }
        pdf.push_str(&format!(
            "trailer\n<< /Size 4 /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref}\n%%EOF\n"
        ));
        let doc = pdfium
            .load_pdf_from_byte_vec(pdf.into_bytes(), None)
            .unwrap();
        let info = doc.metadata();
        assert_eq!(
            info.get_custom("Custom", 10),
            PdfMetadataValue::Value("true".into())
        );
        assert_eq!(info.get_custom("Custom", 9), PdfMetadataValue::TooLarge);
        assert_eq!(info.get_custom("Long", 10), PdfMetadataValue::TooLarge);
        assert_eq!(
            info.get_custom("Empty", 2),
            PdfMetadataValue::Value(String::new())
        );
        assert_eq!(
            info.get_custom("Unicode", 6),
            PdfMetadataValue::Value("中文".into())
        );
        assert_eq!(
            info.get_custom("Missing", 2),
            PdfMetadataValue::Value(String::new())
        );
        assert_eq!(
            info.get_custom("Expanded", 10),
            PdfMetadataValue::Value("中文测试".into())
        );
        assert_eq!(info.get_custom("Custom\0", 12), PdfMetadataValue::Invalid);
    }
}

impl<'a> PdfiumLibraryBindingsAccessor<'a> for PdfMetadata<'a> {}

#[cfg(feature = "thread_safe")]
unsafe impl<'a> Send for PdfMetadata<'a> {}

#[cfg(feature = "thread_safe")]
unsafe impl<'a> Sync for PdfMetadata<'a> {}
