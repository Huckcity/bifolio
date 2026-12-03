//! LISA SRX 2.0 segmentation engine (Walking Skeleton).

use bifolio_core::{
    BifolioError, LocaleId, Result, RichText, Segment, SegmentationResult, SegmentedSpan, Segmenter,
};

const COMMON_ABBREVS: &[&str] = &[
    "mr.", "mrs.", "ms.", "dr.", "prof.", "sr.", "jr.", "st.", "vs.", "etc.", "e.g.", "i.e.",
    "fig.", "no.", "vol.", "approx.", "z.b.", "d.h.", "bzw.", "usw.",
];

/// Walking-skeleton SRX 2.0 segmenter implementing `bifolio_core::Segmenter`.
#[derive(Debug, Default, Clone)]
pub struct SrxSegmenter;

impl SrxSegmenter {
    /// Emit a schema-valid LISA SRX 2.0 XML ruleset for `srx20.xsd` validation.
    pub fn export_default_srx() -> &'static str {
        r#"<?xml version="1.0" encoding="UTF-8"?>
<srx version="2.0" xmlns="http://www.lisa.org/srx20">
  <header segmentsubflows="yes" cascade="yes">
    <formathandle type="start" include="no"/>
    <formathandle type="end" include="yes"/>
    <formathandle type="isolated" include="no"/>
  </header>
  <body>
    <languagerules>
      <languagerule languagerulename="English">
        <rule break="no">
          <beforebreak>\b(Mr|Mrs|Ms|Dr|Prof|Sr|Jr|St|vs|etc|e\.g|i\.e)\.</beforebreak>
          <afterbreak>\s</afterbreak>
        </rule>
      </languagerule>
      <languagerule languagerulename="Default">
        <rule break="yes">
          <beforebreak>[\.!\?。！？؟]+</beforebreak>
          <afterbreak>\s+</afterbreak>
        </rule>
      </languagerule>
    </languagerules>
    <maprules>
      <languagemap languagepattern="[Ee][Nn].*" languagerulename="English"/>
      <languagemap languagepattern=".*" languagerulename="Default"/>
    </maprules>
  </body>
</srx>
"#
    }
}

impl Segmenter for SrxSegmenter {
    fn segment(&self, text: &str, locale: &LocaleId) -> Result<SegmentationResult> {
        if text.is_empty() {
            return Ok(SegmentationResult {
                locale: locale.clone(),
                original: String::new(),
                segments: Vec::new(),
            });
        }

        let mut spans = Vec::new();
        let mut start = 0usize;
        let chars: Vec<(usize, char)> = text.char_indices().collect();

        for idx in 0..chars.len() {
            let (byte_pos, ch) = chars[idx];
            let is_cjk_end = matches!(ch, '。' | '！' | '？');
            let is_punct = matches!(ch, '.' | '!' | '?' | '؟');
            if !is_cjk_end && !is_punct {
                continue;
            }

            let next_pos = byte_pos + ch.len_utf8();
            let after_ws = chars.get(idx + 1).is_some_and(|(_, c)| c.is_whitespace());
            let should_break = if is_cjk_end {
                true
            } else if after_ws {
                !ends_with_abbreviation(&text[start..next_pos])
            } else {
                false
            };

            if should_break {
                let raw = &text[start..next_pos];
                let trimmed = raw.trim();
                if !trimmed.is_empty() {
                    let lead_len = raw.len() - raw.trim_start().len();
                    let seg_start = start + lead_len;
                    let seg_end = seg_start + trimmed.len();
                    spans.push(SegmentedSpan {
                        text: trimmed.to_string(),
                        start_byte: seg_start,
                        end_byte: seg_end,
                        leading_ws: raw[..lead_len].to_string(),
                        trailing_ws: raw[lead_len + trimmed.len()..].to_string(),
                    });
                }
                start = next_pos;
            }
        }

        if start < text.len() {
            let raw = &text[start..];
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                let lead_len = raw.len() - raw.trim_start().len();
                let seg_start = start + lead_len;
                let seg_end = seg_start + trimmed.len();
                spans.push(SegmentedSpan {
                    text: trimmed.to_string(),
                    start_byte: seg_start,
                    end_byte: seg_end,
                    leading_ws: raw[..lead_len].to_string(),
                    trailing_ws: raw[lead_len + trimmed.len()..].to_string(),
                });
            }
        }

        Ok(SegmentationResult {
            locale: locale.clone(),
            original: text.to_string(),
            segments: spans,
        })
    }

    fn merge(&self, segments: &[Segment]) -> Result<Segment> {
        let first = segments
            .first()
            .ok_or_else(|| BifolioError::InvalidArgument("cannot merge empty segments".into()))?;
        let mut merged = first.clone();
        let src = segments
            .iter()
            .map(|s| s.source.plain_text())
            .collect::<Vec<_>>()
            .join(" ");
        merged.source = RichText::plain(src);
        let trg_parts: Vec<String> = segments
            .iter()
            .filter_map(|s| s.target.as_ref().map(RichText::plain_text))
            .collect();
        merged.target = if trg_parts.is_empty() {
            None
        } else {
            Some(RichText::plain(trg_parts.join(" ")))
        };
        Ok(merged)
    }

    fn split(&self, segment: &Segment, byte_offset: usize) -> Result<(Segment, Segment)> {
        let src = segment.source.plain_text();
        if byte_offset == 0 || byte_offset >= src.len() || !src.is_char_boundary(byte_offset) {
            return Err(BifolioError::InvalidArgument(format!(
                "invalid split byte offset {byte_offset} for segment of length {}",
                src.len()
            )));
        }
        let mut left = segment.clone();
        let mut right = segment.clone();
        left.id = format!("{}_a", segment.id);
        right.id = format!("{}_b", segment.id);
        left.source = RichText::plain(src[..byte_offset].trim_end());
        right.source = RichText::plain(src[byte_offset..].trim_start());
        right.target = None;
        Ok((left, right))
    }
}

fn ends_with_abbreviation(prefix: &str) -> bool {
    let last_token = prefix
        .split_whitespace()
        .last()
        .unwrap_or("")
        .to_ascii_lowercase();
    COMMON_ABBREVS.contains(&last_token.as_str())
}
