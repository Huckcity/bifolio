//! Bifolio ICU MessageFormat 1 & 2, Unicode CLDR 49 cardinal/ordinal plural rules,
//! Mozilla Fluent 1.0 `.ftl` parser, multi-format placeholder extraction, and
//! deterministic pseudo-localization / RTL simulation engine.

pub mod cldr;
pub mod fluent;
pub mod icu_mf1;
pub mod icu_mf2;
pub mod placeholders;
pub mod pseudo;

use bifolio_core::{
    IcuEngine, IcuNode, LocaleId, Placeholder, PluralCategory, PseudoConfig, PseudoResult, Result,
};

pub use cldr::{
    Operand, PluralOperands, eval_ldml_condition, evaluate_plural, plural_categories_for_locale,
    supported_locales,
};
pub use fluent::{
    FtlAttribute, FtlCallArguments, FtlDiagnostic, FtlEntry, FtlExpression, FtlInlineExpression,
    FtlMessage, FtlMessageSummary, FtlNamedArgument, FtlParseSummary, FtlPattern,
    FtlPatternElement, FtlResource, FtlTerm, FtlTermSummary, FtlVariant, FtlVariantKey, parse_ftl,
    parse_ftl_summary,
};
pub use icu_mf1::{extract_icu_placeholders, parse_icu_mf1};
pub use icu_mf2::{
    Mf2Ast, Mf2Body, Mf2Expression, Mf2Markup, Mf2MarkupKind, Mf2Operand, Mf2Part, Mf2Variant,
    looks_like_mf2_complex, parse_mf2, parse_mf2_ast,
};
pub use placeholders::extract_all_placeholders;
pub use pseudo::pseudo_localize as run_pseudo_localize;

/// Production ICU / CLDR 49 / Fluent / Placeholder / Pseudo-L10n engine implementing
/// `bifolio_core::IcuEngine`.
#[derive(Debug, Default, Clone)]
pub struct DefaultIcuEngine;

impl DefaultIcuEngine {
    /// Evaluate the CLDR 49 cardinal (`ordinal == false`) or ordinal (`ordinal == true`)
    /// plural category from an exact decimal, scientific (`1e6`), or compact (`1.2c6`) string,
    /// preserving trailing fraction zeros (`"1"` vs `"1.0"`).
    pub fn plural_category_str(
        &self,
        locale: &LocaleId,
        value: &str,
        ordinal: bool,
    ) -> Result<PluralCategory> {
        let operands = PluralOperands::parse(value)?;
        Ok(evaluate_plural(locale, &operands, ordinal))
    }

    /// Return the CLDR 49 plural categories required by `locale`.
    pub fn plural_categories(&self, locale: &LocaleId, ordinal: bool) -> Vec<PluralCategory> {
        plural_categories_for_locale(locale, ordinal)
    }

    /// Parse a Mozilla Fluent `.ftl` source string into a full `FtlResource` AST.
    pub fn parse_fluent(&self, source: &str) -> FtlResource {
        parse_ftl(source)
    }

    /// Parse a Mozilla Fluent `.ftl` source string into the CLI summary report.
    pub fn parse_fluent_summary(&self, source: &str) -> FtlParseSummary {
        parse_ftl_summary(source)
    }

    /// Parse an ICU MessageFormat 2.0 (MF2) string into its rich `Mf2Ast`.
    pub fn parse_mf2(&self, input: &str) -> Result<Mf2Ast> {
        parse_mf2_ast(input)
    }
}

impl IcuEngine for DefaultIcuEngine {
    fn parse_icu(&self, input: &str) -> Result<Vec<IcuNode>> {
        if looks_like_mf2_complex(input) {
            parse_mf2(input)
        } else {
            parse_icu_mf1(input)
        }
    }

    fn validate_icu(&self, input: &str) -> Result<()> {
        let _ = self.parse_icu(input)?;
        Ok(())
    }

    fn plural_category(
        &self,
        locale: &LocaleId,
        value: f64,
        ordinal: bool,
    ) -> Result<PluralCategory> {
        let operands = PluralOperands::from_f64(value)?;
        Ok(evaluate_plural(locale, &operands, ordinal))
    }

    fn extract_placeholders(&self, input: &str) -> Vec<Placeholder> {
        extract_all_placeholders(input)
    }

    fn pseudo_localize(&self, input: &str, config: &PseudoConfig) -> Result<PseudoResult> {
        pseudo::pseudo_localize(input, config)
    }
}

#[cfg(test)]
mod tests {
    use bifolio_core::{
        IcuEngine, IcuNode, LocaleId, PlaceholderKind, PluralCategory, PseudoConfig,
    };

    use super::*;

    #[test]
    fn cldr_operands_exact_decimal_and_compact() {
        let op1 = PluralOperands::parse("1").unwrap();
        assert_eq!(
            (op1.i, op1.v, op1.w, op1.f, op1.t, op1.c),
            (1, 0, 0, 0, 0, 0)
        );

        let op1_0 = PluralOperands::parse("1.0").unwrap();
        assert_eq!(
            (op1_0.i, op1_0.v, op1_0.w, op1_0.f, op1_0.t, op1_0.c),
            (1, 1, 0, 0, 0, 0)
        );

        let op_dec = PluralOperands::parse("1.20").unwrap();
        assert_eq!(
            (op_dec.i, op_dec.v, op_dec.w, op_dec.f, op_dec.t, op_dec.c),
            (1, 2, 1, 20, 2, 0)
        );

        let op_compact = PluralOperands::parse("1.0000001c6").unwrap();
        assert_eq!(
            (
                op_compact.i,
                op_compact.v,
                op_compact.w,
                op_compact.f,
                op_compact.t,
                op_compact.c
            ),
            (1_000_000, 1, 1, 1, 1, 6)
        );
        assert_eq!(op_compact.e(), 6);

        let op_neg_exp = PluralOperands::parse("-2.5e-2").unwrap();
        assert_eq!(
            (
                op_neg_exp.i,
                op_neg_exp.v,
                op_neg_exp.w,
                op_neg_exp.f,
                op_neg_exp.t,
                op_neg_exp.c
            ),
            (0, 3, 3, 25, 25, 0)
        );

        // Huge integer (> u128::MAX) still evaluates modulo safely without overflow.
        let huge = PluralOperands::parse("100000000000000000000000000000000000000000021").unwrap();
        let ru = LocaleId::parse("ru").unwrap();
        assert_eq!(evaluate_plural(&ru, &huge, false), PluralCategory::One);
    }

    #[test]
    fn cldr_49_locale_coverage_and_edge_cases() {
        assert_eq!(supported_locales(false).len(), 225);
        assert_eq!(supported_locales(true).len(), 109);

        let engine = DefaultIcuEngine;
        let en = LocaleId::parse("en-US").unwrap();
        assert_eq!(
            engine.plural_category_str(&en, "1", false).unwrap(),
            PluralCategory::One
        );
        assert_eq!(
            engine.plural_category_str(&en, "1.0", false).unwrap(),
            PluralCategory::Other
        );
        assert_eq!(
            engine.plural_category_str(&en, "21", true).unwrap(),
            PluralCategory::One
        );
        assert_eq!(
            engine.plural_category_str(&en, "11", true).unwrap(),
            PluralCategory::Other
        );
        assert_eq!(
            engine.plural_category_str(&en, "22", true).unwrap(),
            PluralCategory::Two
        );
        assert_eq!(
            engine.plural_category_str(&en, "23", true).unwrap(),
            PluralCategory::Few
        );

        let fr = LocaleId::parse("fr").unwrap();
        assert_eq!(
            engine.plural_category_str(&fr, "1000000", false).unwrap(),
            PluralCategory::Many
        );
        assert_eq!(
            engine.plural_category_str(&fr, "1c6", false).unwrap(),
            PluralCategory::Many
        );
        assert_eq!(
            engine.plural_category_str(&fr, "1c3", false).unwrap(),
            PluralCategory::Other
        );

        let ar = LocaleId::parse("ar").unwrap();
        assert_eq!(
            engine.plural_categories(&ar, false),
            vec![
                PluralCategory::Zero,
                PluralCategory::One,
                PluralCategory::Two,
                PluralCategory::Few,
                PluralCategory::Many,
                PluralCategory::Other
            ]
        );
        assert_eq!(
            engine.plural_category_str(&ar, "3.0", false).unwrap(),
            PluralCategory::Few
        );
        assert_eq!(
            engine.plural_category_str(&ar, "3.5", false).unwrap(),
            PluralCategory::Other
        );

        let pt_pt = LocaleId::parse("pt-PT").unwrap();
        assert_eq!(
            engine.plural_category_str(&pt_pt, "0", false).unwrap(),
            PluralCategory::Other
        );
        let pt_br = LocaleId::parse("pt-BR").unwrap();
        assert_eq!(
            engine.plural_category_str(&pt_br, "0", false).unwrap(),
            PluralCategory::One
        );

        // Dynamic LDML condition evaluation
        let op = PluralOperands::parse("22").unwrap();
        assert!(eval_ldml_condition("n % 10 = 2 and n % 100 != 12", &op).unwrap());
    }

    #[test]
    fn icu_mf1_escaping_tags_and_nesting() {
        let engine = DefaultIcuEngine;
        assert!(
            engine
                .validate_icu("Quoted braces: '{not_a_placeholder}' but {real_var} is")
                .is_ok()
        );
        let phs =
            engine.extract_placeholders("Quoted braces: '{not_a_placeholder}' but {real_var} is");
        let names: Vec<_> = phs.iter().filter_map(|p| p.name.as_deref()).collect();
        assert_eq!(names, vec!["real_var"]);

        let phs2 =
            engine.extract_placeholders("Multiple ''quotes'' around ''{escaped}'' and {live}");
        let names2: Vec<_> = phs2.iter().filter_map(|p| p.name.as_deref()).collect();
        assert_eq!(names2, vec!["escaped", "live"]);

        let nested = "{gender, select, female {{count, plural, offset:1 =0 {None} one {# cat for {who}} other {# cats}}} other {They}}";
        let ast = engine.parse_icu(nested).unwrap();
        assert!(matches!(ast.first(), Some(IcuNode::Select { .. })));
        let nested_vars: Vec<_> = engine
            .extract_placeholders(nested)
            .into_iter()
            .filter_map(|p| p.name)
            .collect();
        assert_eq!(nested_vars, vec!["gender", "count", "who"]);

        assert!(engine.validate_icu("<b>unclosed").is_err());
        assert!(engine.validate_icu("<b>mismatch</i>").is_err());
        assert!(engine.validate_icu("</b>stray").is_err());
        assert!(engine.validate_icu("Self closing <br/> for {x}").is_ok());
        assert!(
            engine
                .validate_icu("{count, plural, one {# item}}")
                .is_err()
        );
        assert!(
            engine
                .validate_icu("{count, plural, one {a} one {b} other {c}}")
                .is_err()
        );
        assert!(engine.validate_icu("{n, number, }").is_err());
        assert!(engine.validate_icu("{a b}").is_err());
    }

    #[test]
    fn icu_mf2_declarations_matcher_and_markup() {
        let engine = DefaultIcuEngine;
        let msg = ".input {$count :number}\n.local $label = {|items|}\n.match $count\none {{You have {#b}{$count}{/b} item}}\n* {{You have {$count} {$label}}}";
        let nodes = engine.parse_icu(msg).unwrap();
        assert_eq!(nodes.len(), 1);
        match &nodes[0] {
            IcuNode::Mf2Message { declarations, body } => {
                assert_eq!(declarations.len(), 2);
                assert_eq!(declarations[0].name, "count");
                assert!(declarations[0].is_input);
                assert_eq!(declarations[1].name, "label");
                assert!(!declarations[1].is_input);
                assert_eq!(body.len(), 1);
            }
            other => panic!("expected Mf2Message, got {other:?}"),
        }

        // Missing catch-all `*` must fail
        assert!(engine.parse_mf2(".match $x\none {{Only one}}").is_err());

        // Simple MF2 message
        let simple = engine
            .parse_mf2("Hello {$name :string} \\{literal\\}!")
            .unwrap();
        assert!(matches!(simple.body, Mf2Body::Pattern(_)));
    }

    #[test]
    fn fluent_ast_dedent_and_errors() {
        let src = "\
### Resource comment
-brand = Bifolio
welcome =
    Hello, { $user }!
    Welcome to { -brand }.
    .title = { $count ->
        [one] One item
       *[other] { NUMBER($count) } items
    }
";
        let summary = parse_ftl_summary(src);
        assert!(summary.ok, "diagnostics: {:?}", summary.diagnostics);
        assert_eq!(summary.messages.len(), 1);
        assert_eq!(summary.messages[0].id, "welcome");
        assert!(summary.messages[0].has_value);
        assert_eq!(summary.messages[0].attributes, vec!["title"]);
        assert_eq!(summary.messages[0].variables, vec!["count", "user"]);
        assert_eq!(summary.terms.len(), 1);
        assert_eq!(summary.terms[0].id, "-brand");

        // Error cases
        assert!(!parse_ftl_summary("empty =\n").ok);
        assert!(!parse_ftl_summary("-no-val =\n    .attr = x\n").ok);
        assert!(!parse_ftl_summary("bad = { -term.attr }\n").ok);
        assert!(!parse_ftl_summary("bad = { msg ->\n   *[a] x\n}\n").ok);
        assert!(!parse_ftl_summary("bad = { lower($x) }\n").ok);
        assert!(!parse_ftl_summary("bad = { $x ->\n    [a] x\n}\n").ok);
        assert!(!parse_ftl_summary("bad = { $x ->\n   *[a] x\n   *[b] y\n}\n").ok);
        assert!(!parse_ftl_summary("bad = stray } brace\n").ok);
    }

    #[test]
    fn multi_format_placeholders_and_pseudo_l10n() {
        let engine = DefaultIcuEngine;
        let phs = engine.extract_placeholders(
            "Hello %1$s, %(user)s, %{ruby}, {{app}}, ${env}, {$count}, {-brand}, %@, %.2f, 100%% 50% complete <b>now</b>!",
        );
        let kinds: Vec<_> = phs.iter().map(|p| p.kind).collect();
        assert!(kinds.contains(&PlaceholderKind::AndroidPositional));
        assert!(kinds.contains(&PlaceholderKind::PythonNamed));
        assert!(kinds.contains(&PlaceholderKind::DoubleBrace));
        assert!(kinds.contains(&PlaceholderKind::DollarBrace));
        assert!(kinds.contains(&PlaceholderKind::FluentVariable));
        assert!(kinds.contains(&PlaceholderKind::FluentTerm));
        assert!(kinds.contains(&PlaceholderKind::AppleFormat));
        assert!(kinds.contains(&PlaceholderKind::Printf));
        assert!(kinds.contains(&PlaceholderKind::HtmlTag));
        // Ensure `%%` and `50% complete` were NOT extracted as printf placeholders
        assert!(!phs.iter().any(|p| p.raw.contains("%%") || p.raw == "% c"));

        let cfg = PseudoConfig {
            expansion_ratio: 1.4,
            accented: true,
            brackets: true,
            mirror_rtl: true,
            bidi_controls: true,
            preserve_placeholders: true,
            preserve_tags: true,
            seed: 42,
        };
        let input = "Click <b>{link}</b> for %1$s";
        let res1 = engine.pseudo_localize(input, &cfg).unwrap();
        let res2 = engine.pseudo_localize(input, &cfg).unwrap();
        assert_eq!(res1.transformed, res2.transformed);
        assert!(res1.transformed.contains("{link}"));
        assert!(res1.transformed.contains("%1$s"));
        assert!(res1.transformed.contains("<b>"));
        assert!(res1.transformed.contains("</b>"));
        assert!(res1.transformed.starts_with('['));
        assert!(res1.transformed.ends_with(']'));
        assert!(res1.expansion_actual >= 1.4);
        // Verify balanced Unicode Bidi isolation controls (RLI + LRI count == PDI count)
        let opens = res1
            .transformed
            .chars()
            .filter(|&c| c == '\u{2066}' || c == '\u{2067}')
            .count();
        let closes = res1
            .transformed
            .chars()
            .filter(|&c| c == '\u{2069}')
            .count();
        assert_eq!(opens, closes);
        assert!(opens >= 1);
    }

    #[test]
    fn fuzz_regressions_fluent_utf8_escape_and_cldr_bounded_exponent() {
        // Exact 11-byte libFuzzer crash input in fluent.rs::parse_unicode_escape
        let fuzz_ftl = std::str::from_utf8(b"m={\"\\u\\u\xef\xbb\xbf").expect("valid utf8");
        let summary = parse_ftl_summary(fuzz_ftl);
        assert!(!summary.ok);

        // Exact libFuzzer OOM / i32::MIN overflow triggers in cldr::PluralOperands::parse
        assert!(PluralOperands::parse("1c699990995").is_err());
        assert!(
            PluralOperands::parse("-999999999999999999999999999999999999100010c699990995").is_err()
        );
        assert!(PluralOperands::parse("1e-2147483648").is_err());
        assert!(PluralOperands::parse("1e2147483647").is_err());
        // Legitimate CLDR compact exponents still parse cleanly
        let valid_compact = PluralOperands::parse("1.2c6").expect("valid compact");
        assert_eq!(valid_compact.c, 6);
        assert_eq!(valid_compact.i, 1_200_000);
    }

    #[test]
    fn fuzz_regressions_bounded_recursion_depth_fluent_and_icu() {
        // Exact minimal libFuzzer stack-overflow reproducer from fuzz_fluent:
        // `"a=" + "{".repeat(6000)`
        let deep_open_braces = format!("a={}", "{".repeat(6000));
        let summary = parse_ftl_summary(&deep_open_braces);
        assert!(!summary.ok);
        assert!(
            summary
                .diagnostics
                .iter()
                .any(|d| d.message.contains("E0030") && d.message.contains("nesting depth")),
            "expected E0030 nesting depth error, got: {:?}",
            summary.diagnostics
        );

        // Balanced deeply nested Fluent placeables
        let deep_balanced_braces = format!("a = {}\"x\"{}", "{".repeat(200), "}".repeat(200));
        let summary = parse_ftl_summary(&deep_balanced_braces);
        assert!(!summary.ok);
        assert!(
            summary
                .diagnostics
                .iter()
                .any(|d| d.message.contains("E0030"))
        );

        // Deeply nested Fluent function calls: `F(F(F(...)))`
        let deep_calls = format!("a = {{ {}$x{} }}", "F(".repeat(200), ")".repeat(200));
        let summary = parse_ftl_summary(&deep_calls);
        assert!(!summary.ok);
        assert!(
            summary
                .diagnostics
                .iter()
                .any(|d| d.message.contains("E0030"))
        );

        // Deeply nested Fluent term calls: `-t(-t(...))`
        let deep_term_calls = format!("a = {{ {}$x{} }}", "-t(".repeat(200), ")".repeat(200));
        let summary = parse_ftl_summary(&deep_term_calls);
        assert!(!summary.ok);
        assert!(
            summary
                .diagnostics
                .iter()
                .any(|d| d.message.contains("E0030"))
        );

        // Deeply nested Fluent select expressions
        let deep_selects = format!(
            "a = {}ok{}",
            "{ $x ->\n   *[a] ".repeat(100),
            "\n}".repeat(100)
        );
        let summary = parse_ftl_summary(&deep_selects);
        assert!(!summary.ok);
        assert!(
            summary
                .diagnostics
                .iter()
                .any(|d| d.message.contains("E0030"))
        );

        // Deeply nested ICU MF1 select / plural / rich tags
        let deep_icu_select = format!(
            "{}ok{}",
            "{a, select, other {".repeat(200),
            "}}".repeat(200)
        );
        assert!(parse_icu_mf1(&deep_icu_select).is_err());

        let deep_icu_plural = format!("{}#{}", "{n, plural, other {".repeat(200), "}}".repeat(200));
        assert!(parse_icu_mf1(&deep_icu_plural).is_err());

        let deep_icu_tags = format!("{}x{}", "<b>".repeat(200), "</b>".repeat(200));
        assert!(parse_icu_mf1(&deep_icu_tags).is_err());

        // Legitimate moderate nesting still succeeds cleanly
        let ok_ftl = "a = { $x ->\n   *[one] { $y ->\n       *[a] { NUMBER($z) }\n    }\n}\n";
        assert!(parse_ftl_summary(ok_ftl).ok);
        let ok_icu = "<b><i>{g, select, female {{n, plural, one {1 item} other {# items}}} other {other}}</i></b>";
        assert!(parse_icu_mf1(ok_icu).is_ok());
    }
}
