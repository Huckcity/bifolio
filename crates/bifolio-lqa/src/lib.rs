//! Automated Localization QA engine (`bifolio-lqa`) implementing 44 deterministic
//! rules across 7 LQA categories, MQM quality scoring, and OASIS SARIF 2.1.0 reporting.

mod consistency;
mod context;
mod icu;
mod numbers_punct;
mod placeholders;
pub mod rules;
mod tags;
mod terminology;
mod ui_bidi;

use std::collections::{BTreeMap, BTreeSet};

use bifolio_core::{
    Document, Glossary, LqaChecker, LqaConfig, LqaReport, LqaSeverity, Result,
    SarifArtifactLocation, SarifDriver, SarifLocation, SarifMessage, SarifPhysicalLocation,
    SarifRegion, SarifReport, SarifResult, SarifRule, SarifRun, SarifTool,
};

use crate::context::{IssueSink, SegmentCtx};
use crate::rules::lookup_rule;

pub use crate::rules::{ALL_RULES, RuleDescriptor};

/// Production 44-rule deterministic LQA checker implementing `bifolio_core::LqaChecker`.
#[derive(Debug, Default, Clone)]
pub struct DefaultLqaChecker;

impl DefaultLqaChecker {
    /// Return the static catalog of all deterministic LQA rules supported by this engine.
    pub fn rule_catalog(&self) -> &'static [RuleDescriptor] {
        ALL_RULES
    }
}

impl LqaChecker for DefaultLqaChecker {
    fn check(
        &self,
        doc: &Document,
        config: &LqaConfig,
        glossary: Option<&Glossary>,
    ) -> Result<LqaReport> {
        let mut sink = IssueSink::new(config);
        let mut checked_segments = 0usize;
        let mut checked_words = 0usize;

        for (file, unit, seg) in doc.all_segments() {
            if !unit.translate {
                continue;
            }
            checked_segments += 1;
            let src = seg.source.plain_text();
            checked_words += src.split_whitespace().count();

            let src_locale = file.source_locale.as_ref().unwrap_or(&doc.source_locale);
            let trg_locale = file.target_locale.as_ref().or(doc.target_locale.as_ref());

            let Some(ref trg_rt) = seg.target else {
                if !src.trim().is_empty() {
                    sink.emit_with_severity(
                        rules::COMP_EMPTY_TARGET,
                        Some(LqaSeverity::Warning),
                        &file.id,
                        &unit.id,
                        &seg.id,
                        "Missing target translation",
                        Some(&src),
                        None,
                        None,
                        None,
                    );
                }
                continue;
            };

            let trg = trg_rt.plain_text();
            if trg.trim().is_empty() && !src.trim().is_empty() && trg_rt.tags().is_empty() {
                sink.emit(
                    rules::COMP_EMPTY_TARGET,
                    &file.id,
                    &unit.id,
                    &seg.id,
                    "Empty target translation for non-empty source",
                    Some(&src),
                    Some(&trg),
                    None,
                    None,
                );
                continue;
            }

            let is_icu_plural = icu::has_icu_plural(&src) || icu::has_icu_plural(&trg);
            let ctx = SegmentCtx {
                file,
                unit,
                segment: seg,
                source_locale: src_locale,
                target_locale: trg_locale,
                source_text: &src,
                target_text: &trg,
                target_rt: trg_rt,
                is_icu_plural,
            };

            // Category 1: Tags & Inline Markup
            tags::check_tags(&ctx, &mut sink);

            // Category 2: ICU MessageFormat & CLDR Plurals
            icu::check_icu(&ctx, &mut sink);

            // Category 3: Placeholders
            placeholders::check_placeholders(&ctx, &mut sink);

            // Category 4: Numbers, Currencies, URLs, Emails, Escapes, Whitespace & Punctuation
            numbers_punct::check_numbers_and_punctuation(&ctx, &mut sink);

            // Category 5: Terminology / TBX Glossary
            if config.check_glossary
                && let Some(gloss) = glossary
            {
                terminology::check_terminology(&ctx, gloss, &mut sink);
            }

            // Category 6: UI Length, Rendered Width, Expansion & RTL/Bidi
            ui_bidi::check_ui_and_bidi(&ctx, config, &mut sink);

            // Category 7 (segment-level): Untranslated Copy, Truncation & Duplicate Words
            consistency::check_segment_completeness(&ctx, &mut sink);
        }

        // Category 7 (document-level): Cross-segment Consistency
        if config.check_consistency {
            consistency::check_document_consistency(doc, &mut sink);
        }

        let issues = sink.into_issues();
        let mut counts_by_severity = BTreeMap::new();
        let mut counts_by_category = BTreeMap::new();
        let mut total_penalty = 0.0f32;
        let mut failed_by_sev = false;

        for issue in &issues {
            let sev_key = format!("{:?}", issue.severity).to_lowercase();
            *counts_by_severity.entry(sev_key).or_insert(0) += 1;
            let cat_key = format!("{:?}", issue.category).to_lowercase();
            *counts_by_category.entry(cat_key).or_insert(0) += 1;
            total_penalty += issue.penalty_weight;
            if issue.severity >= config.fail_on_severity {
                failed_by_sev = true;
            }
        }

        let denom = (checked_words.max(1)) as f32;
        let mqm_score = (100.0 - (total_penalty / denom) * 100.0).clamp(0.0, 100.0);
        let passed = !failed_by_sev && mqm_score >= config.mqm_pass_threshold;

        Ok(LqaReport {
            document_id: doc.id.clone(),
            source_locale: doc.source_locale.clone(),
            target_locale: doc.target_locale.clone(),
            checked_segments,
            checked_words,
            issues,
            counts_by_severity,
            counts_by_category,
            mqm_score,
            passed,
        })
    }

    fn to_sarif(&self, report: &LqaReport, artifact_uri: &str) -> SarifReport {
        let mut seen_rules = BTreeSet::new();
        let mut sarif_rules = Vec::new();
        let mut results = Vec::new();

        for issue in &report.issues {
            let rid = issue.rule_id.as_str();
            if seen_rules.insert(rid.to_string()) {
                let (name, desc) = match lookup_rule(rid) {
                    Some(d) => (d.name.to_string(), d.short_description.to_string()),
                    None => (
                        format!("{:?}", issue.category),
                        format!("Bifolio LQA rule {rid}"),
                    ),
                };
                sarif_rules.push(SarifRule {
                    id: rid.to_string(),
                    name,
                    short_description: SarifMessage { text: desc },
                });
            }

            let mut props = BTreeMap::new();
            props.insert("segmentId".to_string(), issue.segment_id.clone());
            if let Some(ref fid) = issue.file_id {
                props.insert("fileId".to_string(), fid.clone());
            }
            if let Some(ref uid) = issue.unit_id {
                props.insert("unitId".to_string(), uid.clone());
            }
            props.insert("category".to_string(), format!("{:?}", issue.category));
            props.insert("mqmDimension".to_string(), format!("{:?}", issue.mqm));
            props.insert("severity".to_string(), format!("{:?}", issue.severity));
            if let Some(ref sug) = issue.suggestion {
                props.insert("suggestion".to_string(), sug.clone());
            }

            let region = issue.span.and_then(|(start, end)| {
                (end >= start).then_some(SarifRegion {
                    start_line: None,
                    start_column: None,
                    byte_offset: Some(start),
                    byte_length: Some(end - start),
                })
            });

            results.push(SarifResult {
                rule_id: rid.to_string(),
                level: issue.severity.sarif_level().to_string(),
                message: SarifMessage {
                    text: issue.message.clone(),
                },
                locations: vec![SarifLocation {
                    physical_location: SarifPhysicalLocation {
                        artifact_location: SarifArtifactLocation {
                            uri: artifact_uri.to_string(),
                        },
                        region,
                    },
                }],
                properties: props,
            });
        }

        SarifReport {
            schema: SarifReport::SCHEMA_URI.to_string(),
            version: SarifReport::VERSION.to_string(),
            runs: vec![SarifRun {
                tool: SarifTool {
                    driver: SarifDriver {
                        name: "Bifolio LQA".to_string(),
                        version: env!("CARGO_PKG_VERSION").to_string(),
                        information_uri: "https://bifolio.io".to_string(),
                        rules: sarif_rules,
                    },
                },
                results,
            }],
        }
    }
}
