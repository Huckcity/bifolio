//! Automated Localization QA engine with MQM scoring and SARIF 2.1.0 output (Walking Skeleton).

use std::collections::{BTreeMap, BTreeSet};

use bifolio_core::{
    Document, Glossary, IcuEngine, LqaCategory, LqaChecker, LqaConfig, LqaIssue, LqaReport,
    LqaRuleId, LqaSeverity, MqmDimension, Result, SarifArtifactLocation, SarifDriver,
    SarifLocation, SarifMessage, SarifPhysicalLocation, SarifReport, SarifResult, SarifRule,
    SarifRun, SarifTool,
};
use bifolio_icu::DefaultIcuEngine;
use regex::Regex;

/// Walking-skeleton LQA checker implementing `bifolio_core::LqaChecker`.
#[derive(Debug, Default, Clone)]
pub struct DefaultLqaChecker;

impl LqaChecker for DefaultLqaChecker {
    fn check(
        &self,
        doc: &Document,
        config: &LqaConfig,
        glossary: Option<&Glossary>,
    ) -> Result<LqaReport> {
        let icu = DefaultIcuEngine;
        let num_re = Regex::new(r"\b\d+(?:[.,]\d+)*\b").expect("valid number regex");
        let mut issues = Vec::new();
        let mut checked_segments = 0usize;
        let mut checked_words = 0usize;

        for (file, unit, seg) in doc.all_segments() {
            if !unit.translate {
                continue;
            }
            checked_segments += 1;
            let src = seg.source.plain_text();
            checked_words += src.split_whitespace().count();

            let Some(ref trg_rt) = seg.target else {
                push_issue(
                    &mut issues,
                    config,
                    LqaIssue {
                        rule_id: LqaRuleId::new("LQA-COMP-001"),
                        category: LqaCategory::ConsistencyAndCompleteness,
                        mqm: MqmDimension::Accuracy,
                        severity: LqaSeverity::Warning,
                        file_id: Some(file.id.clone()),
                        unit_id: Some(unit.id.clone()),
                        segment_id: seg.id.clone(),
                        message: "Missing target translation".to_string(),
                        source_excerpt: Some(src),
                        target_excerpt: None,
                        span: None,
                        suggestion: None,
                        penalty_weight: LqaSeverity::Warning.default_penalty(),
                    },
                );
                continue;
            };
            let trg = trg_rt.plain_text();
            if trg.trim().is_empty() && !src.trim().is_empty() {
                push_issue(
                    &mut issues,
                    config,
                    LqaIssue {
                        rule_id: LqaRuleId::new("LQA-COMP-001"),
                        category: LqaCategory::ConsistencyAndCompleteness,
                        mqm: MqmDimension::Accuracy,
                        severity: LqaSeverity::Error,
                        file_id: Some(file.id.clone()),
                        unit_id: Some(unit.id.clone()),
                        segment_id: seg.id.clone(),
                        message: "Empty target translation for non-empty source".to_string(),
                        source_excerpt: Some(src),
                        target_excerpt: Some(trg),
                        span: None,
                        suggestion: None,
                        penalty_weight: LqaSeverity::Error.default_penalty(),
                    },
                );
                continue;
            }

            // 1. Inline tag parity
            let src_tags: BTreeSet<&str> =
                seg.source.tags().iter().map(|t| t.id.as_str()).collect();
            let trg_tags: BTreeSet<&str> = trg_rt.tags().iter().map(|t| t.id.as_str()).collect();
            if src_tags != trg_tags {
                push_issue(
                    &mut issues,
                    config,
                    LqaIssue {
                        rule_id: LqaRuleId::new("LQA-TAG-001"),
                        category: LqaCategory::Tags,
                        mqm: MqmDimension::DesignAndMarkup,
                        severity: LqaSeverity::Critical,
                        file_id: Some(file.id.clone()),
                        unit_id: Some(unit.id.clone()),
                        segment_id: seg.id.clone(),
                        message: "Inline tag mismatch between source and target".to_string(),
                        source_excerpt: Some(src.clone()),
                        target_excerpt: Some(trg.clone()),
                        span: None,
                        suggestion: None,
                        penalty_weight: LqaSeverity::Critical.default_penalty(),
                    },
                );
            }

            // 2. ICU syntax validation when braces appear
            if (src.contains('{') || trg.contains('{'))
                && !src.contains("{{")
                && !src.contains("{$")
                && let Err(err) = icu.validate_icu(&trg)
            {
                push_issue(
                    &mut issues,
                    config,
                    LqaIssue {
                        rule_id: LqaRuleId::new("LQA-ICU-001"),
                        category: LqaCategory::IcuAndPlurals,
                        mqm: MqmDimension::Internationalization,
                        severity: LqaSeverity::Critical,
                        file_id: Some(file.id.clone()),
                        unit_id: Some(unit.id.clone()),
                        segment_id: seg.id.clone(),
                        message: format!("Invalid ICU syntax in target: {err}"),
                        source_excerpt: Some(src.clone()),
                        target_excerpt: Some(trg.clone()),
                        span: None,
                        suggestion: None,
                        penalty_weight: LqaSeverity::Critical.default_penalty(),
                    },
                );
            }

            // 3. Placeholder parity
            let src_ph: BTreeSet<String> = icu
                .extract_placeholders(&src)
                .into_iter()
                .map(|p| p.raw)
                .collect();
            let trg_ph: BTreeSet<String> = icu
                .extract_placeholders(&trg)
                .into_iter()
                .map(|p| p.raw)
                .collect();
            if src_ph != trg_ph {
                push_issue(
                    &mut issues,
                    config,
                    LqaIssue {
                        rule_id: LqaRuleId::new("LQA-PH-001"),
                        category: LqaCategory::Placeholders,
                        mqm: MqmDimension::Internationalization,
                        severity: LqaSeverity::Critical,
                        file_id: Some(file.id.clone()),
                        unit_id: Some(unit.id.clone()),
                        segment_id: seg.id.clone(),
                        message: format!(
                            "Placeholder mismatch: source={src_ph:?}, target={trg_ph:?}"
                        ),
                        source_excerpt: Some(src.clone()),
                        target_excerpt: Some(trg.clone()),
                        span: None,
                        suggestion: None,
                        penalty_weight: LqaSeverity::Critical.default_penalty(),
                    },
                );
            }

            // 4. Number parity
            let src_nums: BTreeSet<&str> = num_re.find_iter(&src).map(|m| m.as_str()).collect();
            let trg_nums: BTreeSet<&str> = num_re.find_iter(&trg).map(|m| m.as_str()).collect();
            if src_nums != trg_nums {
                push_issue(
                    &mut issues,
                    config,
                    LqaIssue {
                        rule_id: LqaRuleId::new("LQA-NUM-001"),
                        category: LqaCategory::NumbersDatesPunctuation,
                        mqm: MqmDimension::Accuracy,
                        severity: LqaSeverity::Warning,
                        file_id: Some(file.id.clone()),
                        unit_id: Some(unit.id.clone()),
                        segment_id: seg.id.clone(),
                        message: "Numeric values differ between source and target".to_string(),
                        source_excerpt: Some(src.clone()),
                        target_excerpt: Some(trg.clone()),
                        span: None,
                        suggestion: None,
                        penalty_weight: LqaSeverity::Warning.default_penalty(),
                    },
                );
            }

            // 5. Max length constraint
            if let Some(limit) = unit.max_length
                && trg.chars().count() > limit
            {
                push_issue(
                    &mut issues,
                    config,
                    LqaIssue {
                        rule_id: LqaRuleId::new("LQA-LEN-001"),
                        category: LqaCategory::UiLengthAndBidi,
                        mqm: MqmDimension::DesignAndMarkup,
                        severity: LqaSeverity::Error,
                        file_id: Some(file.id.clone()),
                        unit_id: Some(unit.id.clone()),
                        segment_id: seg.id.clone(),
                        message: format!(
                            "Target exceeds max length ({} > {limit} chars)",
                            trg.chars().count()
                        ),
                        source_excerpt: Some(src.clone()),
                        target_excerpt: Some(trg.clone()),
                        span: None,
                        suggestion: None,
                        penalty_weight: LqaSeverity::Error.default_penalty(),
                    },
                );
            }

            // 6. TBX Glossary adherence
            if config.check_glossary
                && let Some(gloss) = glossary
                && let Some(ref target_locale) = doc.target_locale
            {
                let src_low = src.to_lowercase();
                let trg_low = trg.to_lowercase();
                for entry in &gloss.entries {
                    let src_hit = entry.terms.iter().any(|t| {
                        t.locale.same_language(&doc.source_locale)
                            && !t.forbidden
                            && src_low.contains(&t.term.to_lowercase())
                    });
                    if !src_hit {
                        continue;
                    }
                    let expected: Vec<&str> = entry
                        .terms
                        .iter()
                        .filter(|t| t.locale.same_language(target_locale) && !t.forbidden)
                        .map(|t| t.term.as_str())
                        .collect();
                    if !expected.is_empty()
                        && !expected.iter().any(|t| trg_low.contains(&t.to_lowercase()))
                    {
                        push_issue(
                            &mut issues,
                            config,
                            LqaIssue {
                                rule_id: LqaRuleId::new("LQA-TERM-001"),
                                category: LqaCategory::Terminology,
                                mqm: MqmDimension::Terminology,
                                severity: LqaSeverity::Warning,
                                file_id: Some(file.id.clone()),
                                unit_id: Some(unit.id.clone()),
                                segment_id: seg.id.clone(),
                                message: format!(
                                    "Expected glossary term {:?} not found in target",
                                    expected
                                ),
                                source_excerpt: Some(src.clone()),
                                target_excerpt: Some(trg.clone()),
                                span: None,
                                suggestion: expected.first().map(|s| (*s).to_string()),
                                penalty_weight: LqaSeverity::Warning.default_penalty(),
                            },
                        );
                    }
                }
            }
        }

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
        let mut rules = Vec::new();
        let mut results = Vec::new();

        for issue in &report.issues {
            if seen_rules.insert(issue.rule_id.as_str().to_string()) {
                rules.push(SarifRule {
                    id: issue.rule_id.as_str().to_string(),
                    name: format!("{:?}", issue.category),
                    short_description: SarifMessage {
                        text: format!("Bifolio LQA rule {}", issue.rule_id),
                    },
                });
            }
            let mut props = BTreeMap::new();
            props.insert("segmentId".to_string(), issue.segment_id.clone());
            if let Some(ref uid) = issue.unit_id {
                props.insert("unitId".to_string(), uid.clone());
            }
            results.push(SarifResult {
                rule_id: issue.rule_id.as_str().to_string(),
                level: issue.severity.sarif_level().to_string(),
                message: SarifMessage {
                    text: issue.message.clone(),
                },
                locations: vec![SarifLocation {
                    physical_location: SarifPhysicalLocation {
                        artifact_location: SarifArtifactLocation {
                            uri: artifact_uri.to_string(),
                        },
                        region: None,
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
                        rules,
                    },
                },
                results,
            }],
        }
    }
}

fn push_issue(issues: &mut Vec<LqaIssue>, config: &LqaConfig, mut issue: LqaIssue) {
    if !config.enabled_categories.is_empty() && !config.enabled_categories.contains(&issue.category)
    {
        return;
    }
    if config.disabled_rules.contains(&issue.rule_id) {
        return;
    }
    if let Some(&sev) = config.severity_overrides.get(issue.rule_id.as_str()) {
        issue.severity = sev;
        issue.penalty_weight = sev.default_penalty();
    }
    issues.push(issue);
}
