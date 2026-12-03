//! Multi-format lossless localization codec (stub — implemented in WS-2).

use bifolio_core::{Document, FormatCodec, LqaIssue, Result, SourceFormat};

/// Placeholder multi-format codec implementing `bifolio_core::FormatCodec`.
#[derive(Debug, Default, Clone)]
pub struct MultiFormatCodec;

impl FormatCodec for MultiFormatCodec {
    fn supported_formats(&self) -> &[SourceFormat] {
        todo!("WS-2: implement supported_formats")
    }

    fn parse(&self, _input: &[u8], _format: SourceFormat) -> Result<Document> {
        todo!("WS-2: implement format parser")
    }

    fn emit(&self, _doc: &Document, _format: SourceFormat) -> Result<Vec<u8>> {
        todo!("WS-2: implement format emitter")
    }

    fn validate(&self, _input: &[u8], _format: SourceFormat) -> Result<Vec<LqaIssue>> {
        todo!("WS-2: implement format structural validator")
    }
}
