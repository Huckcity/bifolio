//! LISA SRX 2.0 segmentation engine (stub — implemented in WS-3).

use bifolio_core::{LocaleId, Result, Segment, SegmentationResult, Segmenter};

/// Placeholder SRX 2.0 segmenter implementing `bifolio_core::Segmenter`.
#[derive(Debug, Default, Clone)]
pub struct SrxSegmenter;

impl Segmenter for SrxSegmenter {
    fn segment(&self, _text: &str, _locale: &LocaleId) -> Result<SegmentationResult> {
        todo!("WS-3: implement SRX 2.0 segmentation")
    }

    fn merge(&self, _segments: &[Segment]) -> Result<Segment> {
        todo!("WS-3: implement segment merge")
    }

    fn split(&self, _segment: &Segment, _byte_offset: usize) -> Result<(Segment, Segment)> {
        todo!("WS-3: implement segment split")
    }
}
