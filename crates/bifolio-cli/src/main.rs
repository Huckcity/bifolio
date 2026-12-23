//! Unified cross-platform `bifolio` CLI implementing `docs/CLI_CONTRACT.md`.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use bifolio_core::{
    BifolioError, Document, FileUnit, FormatCodec, Glossary, IcuEngine, LicenceStatus, LicenceTier,
    LicenceVerifier, LocaleId, LqaChecker, LqaConfig, LqaSeverity, MatchOrigin, Placeholder,
    Result, RichText, Segment, SegmentState, Segmenter, SourceFormat, TmQuery, TmStore,
    TranslationUnit,
};
use bifolio_format::{MultiFormatCodec, emit_tmx_units, parse_tbx_glossary, parse_tmx_units};
use bifolio_icu::{DefaultIcuEngine, parse_ftl_summary};
use bifolio_licence::{
    DEFAULT_LICENCE_DISPLAY_PATH, ENV_LICENCE_KEY, Ed25519LicenceVerifier, Feature,
    annual_price_gbp, check_feature, load_licence_key, resolve_key_or_file,
};
use bifolio_lqa::DefaultLqaChecker;
use bifolio_srx::SrxSegmenter;
use bifolio_sync::{
    AlignConfig, ReimportOptions, ReviewPackOptions, align_parallel_texts, emit_bifolio_toml,
    export_csv, export_html_review_pack, export_tsv, import_crowdin_bundle, import_lokalise_json,
    parse_bifolio_toml, parse_mqxliff, parse_sdlxliff, plan_sync, reimport_csv, reimport_tsv,
    resolve_target_path, semantic_diff,
};
use bifolio_tm::SqliteTmStore;
use chrono::Utc;
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

const PRICING_URL: &str = "https://bifolio.io/#pricing";
const LICENCE_REQUIRED_EXIT_CODE: u8 = 3;

#[derive(Debug, Parser)]
#[command(
    name = "bifolio",
    version,
    about = "Bifolio — Localization, Translation Memory, ICU/Fluent & Automated LQA CLI"
)]
struct Cli {
    /// Offline Ed25519 licence key (BFL1.*) or path to licence key file
    #[arg(
        long = "licence",
        alias = "license",
        global = true,
        value_name = "KEY_OR_FILE"
    )]
    licence: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Parse a localization file and emit Bifolio Document IR
    Inspect {
        file: PathBuf,
        #[arg(long, default_value = "auto")]
        format: String,
        #[arg(long)]
        json: bool,
    },
    /// Extract a localization file into OASIS XLIFF 2.1
    Extract {
        file: PathBuf,
        #[arg(short = 'o', long)]
        output: PathBuf,
        #[arg(long, default_value = "auto")]
        format: String,
        #[arg(long)]
        source_locale: Option<String>,
        #[arg(long)]
        target_locale: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Reconstruct a target native file from XLIFF 2.1
    Reconstruct {
        xlf: PathBuf,
        #[arg(short = 'o', long)]
        output: PathBuf,
        #[arg(long, default_value = "auto")]
        format: String,
        #[arg(long)]
        json: bool,
    },
    /// Lossless parse -> emit roundtrip in the same format
    Roundtrip {
        file: PathBuf,
        #[arg(short = 'o', long)]
        output: PathBuf,
        #[arg(long, default_value = "auto")]
        format: String,
        #[arg(long)]
        json: bool,
    },
    /// Segment text using LISA SRX 2.0 rules
    Segment {
        #[arg(long, default_value = "en")]
        locale: String,
        #[arg(long)]
        srx: Option<PathBuf>,
        #[arg(long)]
        input: Option<PathBuf>,
        #[arg(long)]
        stdin: bool,
        #[arg(long)]
        batch: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Export built-in default LISA SRX 2.0 XML ruleset
    SrxExport {
        #[arg(short = 'o', long)]
        output: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Parse and validate ICU MessageFormat strings (single or JSONL batch)
    IcuParse {
        #[arg(long)]
        input: Option<PathBuf>,
        #[arg(long)]
        stdin: bool,
        #[arg(long)]
        batch: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Evaluate CLDR 49 cardinal or ordinal plural rules
    IcuPlural {
        #[arg(long, default_value = "en")]
        locale: String,
        #[arg(long, default_value = "cardinal")]
        kind: String,
        #[arg(long)]
        input: Option<PathBuf>,
        #[arg(long)]
        stdin: bool,
        #[arg(long)]
        batch: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Parse Mozilla Fluent .ftl files and emit message/term summaries & diagnostics
    FtlParse {
        file: Option<PathBuf>,
        #[arg(long)]
        batch: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Import TMX 1.4b units into a SQLite TM database
    TmImport {
        tmx: PathBuf,
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Export SQLite TM database to DTD-valid TMX 1.4b
    TmExport {
        #[arg(long)]
        db: PathBuf,
        #[arg(short = 'o', long)]
        output: PathBuf,
        #[arg(long)]
        source: Option<String>,
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Query SQLite TM for exact & fuzzy matches (single or JSONL batch)
    TmQuery {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        source: String,
        #[arg(long)]
        target: String,
        #[arg(long)]
        text: Option<String>,
        #[arg(long)]
        batch: Option<PathBuf>,
        #[arg(long, default_value_t = 50)]
        min_score: u8,
        #[arg(long, default_value_t = 5)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Compute CAT leverage & word-count matrix for a file against a SQLite TM
    TmAnalyze {
        file: PathBuf,
        #[arg(long)]
        db: PathBuf,
        #[arg(long, default_value = "auto")]
        format: String,
        #[arg(long, default_value_t = 50)]
        min_score: u8,
        #[arg(long)]
        json: bool,
    },
    /// Run automated Localization QA checks with MQM & optional SARIF 2.1.0 output
    Lqa {
        file: Option<PathBuf>,
        #[arg(long)]
        glossary: Option<PathBuf>,
        #[arg(long, default_value = "auto")]
        format: String,
        #[arg(long)]
        sarif: Option<PathBuf>,
        #[arg(long)]
        batch: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// End-to-end localization pipeline: ingest -> segment -> TM leverage/pretranslate -> LQA -> reconstruct
    Pipeline {
        input_dir: PathBuf,
        #[arg(long)]
        tm: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        glossary: Option<PathBuf>,
        #[arg(long)]
        locale: Option<String>,
        #[arg(long)]
        sarif: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Offline Ed25519 licence verification and status
    Licence {
        #[command(subcommand)]
        action: LicenceAction,
    },
    /// Structural semantic bilingual diff between two localization files
    Diff {
        base: PathBuf,
        head: PathBuf,
        #[arg(long, default_value = "auto")]
        format: String,
        #[arg(long)]
        markdown: bool,
        #[arg(long)]
        json: bool,
    },
    /// Align two parallel monolingual texts using Gale-Church + anchor alignment into TMX 1.4b
    Align {
        source_file: PathBuf,
        target_file: PathBuf,
        #[arg(long)]
        source: String,
        #[arg(long)]
        target: String,
        #[arg(short = 'o', long)]
        output: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Migrate incumbent packages (SDLXLIFF, MQXLIFF, Lokalise JSON, Crowdin bundle) to Bifolio XLIFF 2.1
    Migrate {
        input: PathBuf,
        #[arg(long)]
        from: String,
        #[arg(short = 'o', long)]
        output: PathBuf,
        #[arg(long)]
        source: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Export printable HTML/TSV/CSV bilingual review pack or re-import an edited TSV/CSV sheet
    ReviewPack {
        file: PathBuf,
        #[arg(short = 'o', long)]
        output: PathBuf,
        #[arg(long, default_value = "auto")]
        format: String,
        #[arg(long, default_value = "html")]
        kind: String,
        #[arg(long)]
        base: Option<PathBuf>,
        #[arg(long)]
        reimport: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Compute multi-locale coverage, stale/missing segments, and CI gate plan from bifolio.toml
    SyncPlan {
        manifest: PathBuf,
        #[arg(long)]
        root: Option<PathBuf>,
        #[arg(long)]
        markdown: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum LicenceAction {
    /// Verify an encoded Bifolio licence token
    Verify {
        key: String,
        #[arg(long)]
        now: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Check current active licence status
    Status {
        #[arg(long)]
        key: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    let codec = MultiFormatCodec;
    let segmenter = SrxSegmenter;
    let icu = DefaultIcuEngine;
    let lqa = DefaultLqaChecker;
    let licence_arg = cli.licence.as_deref();

    match cli.command {
        Commands::Inspect { file, format, json } => {
            let bytes = fs::read(&file)?;
            let fmt = resolve_format(&format, &file, Some(&bytes))?;
            let doc = codec.parse(&bytes, fmt)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&doc)?);
            } else {
                println!(
                    "format={:?} source={} target={:?} files={} segments={}",
                    doc.source_format,
                    doc.source_locale,
                    doc.target_locale,
                    doc.files.len(),
                    doc.total_segments()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Extract {
            file,
            output,
            format,
            source_locale,
            target_locale,
            json,
        } => {
            let bytes = fs::read(&file)?;
            let fmt = resolve_format(&format, &file, Some(&bytes))?;
            let mut doc = codec.parse(&bytes, fmt)?;
            if let Some(sl) = source_locale {
                doc.source_locale = LocaleId::parse(&sl)?;
            }
            if let Some(tl) = target_locale {
                doc.target_locale = Some(LocaleId::parse(&tl)?);
            }
            let out_bytes = codec.emit(&doc, SourceFormat::Xliff21)?;
            if let Some(parent) = output.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(&output, out_bytes)?;
            let units: usize = doc.files.iter().map(|f| f.units.len()).sum();
            let segments = doc.total_segments();
            if json {
                let res = serde_json::json!({
                    "ok": true,
                    "input": file.display().to_string(),
                    "output": output.display().to_string(),
                    "format": fmt,
                    "units": units,
                    "segments": segments
                });
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Reconstruct {
            xlf,
            output,
            format,
            json,
        } => {
            let bytes = fs::read(&xlf)?;
            let doc = codec.parse(&bytes, SourceFormat::Xliff21)?;
            let out_fmt = resolve_format(&format, &output, None)?;
            let out_bytes = codec.emit(&doc, out_fmt)?;
            if let Some(parent) = output.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(&output, out_bytes)?;
            let units: usize = doc.files.iter().map(|f| f.units.len()).sum();
            let segments = doc.total_segments();
            if json {
                let res = serde_json::json!({
                    "ok": true,
                    "input": xlf.display().to_string(),
                    "output": output.display().to_string(),
                    "format": out_fmt,
                    "units": units,
                    "segments": segments
                });
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Roundtrip {
            file,
            output,
            format,
            json,
        } => {
            let bytes = fs::read(&file)?;
            let fmt = resolve_format(&format, &file, Some(&bytes))?;
            let doc = codec.parse(&bytes, fmt)?;
            let out_bytes = codec.emit(&doc, fmt)?;
            if let Some(parent) = output.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(&output, out_bytes)?;
            let units: usize = doc.files.iter().map(|f| f.units.len()).sum();
            let segments = doc.total_segments();
            if json {
                let res = serde_json::json!({
                    "ok": true,
                    "input": file.display().to_string(),
                    "output": output.display().to_string(),
                    "format": fmt,
                    "units": units,
                    "segments": segments
                });
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Segment {
            locale,
            srx: _,
            input,
            stdin,
            batch,
            json,
        } => {
            let default_loc = LocaleId::parse(&locale)?;
            if let Some(batch_path) = batch {
                let t0 = Instant::now();
                let raw = fs::read_to_string(&batch_path)?;
                #[derive(Deserialize)]
                struct SegReq {
                    id: String,
                    locale: Option<String>,
                    text: String,
                }
                let mut results = Vec::new();
                for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                    let req: SegReq = serde_json::from_str(line)?;
                    let loc = match req.locale {
                        Some(l) => LocaleId::parse(&l)?,
                        None => default_loc.clone(),
                    };
                    let seg_res = segmenter.segment(&req.text, &loc)?;
                    results.push(serde_json::json!({
                        "id": req.id,
                        "locale": loc.canonical(),
                        "segments": seg_res.segments
                    }));
                }
                let out = serde_json::json!({
                    "results": results,
                    "elapsed_ms": t0.elapsed().as_secs_f64() * 1000.0
                });
                println!("{}", serde_json::to_string(&out)?);
            } else {
                let text = read_input_text(input, stdin)?;
                let seg_res = segmenter.segment(&text, &default_loc)?;
                if json {
                    let out = serde_json::json!({
                        "locale": seg_res.locale.canonical(),
                        "segments": seg_res.segments
                    });
                    println!("{}", serde_json::to_string_pretty(&out)?);
                } else {
                    for s in seg_res.segments {
                        println!("{}", s.text);
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::SrxExport { output, json } => {
            if let Some(parent) = output.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(&output, SrxSegmenter::export_default_srx())?;
            if json {
                let out = serde_json::json!({
                    "ok": true,
                    "output": output.display().to_string(),
                    "language_rules": 2
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::IcuParse {
            input,
            stdin,
            batch,
            json: _,
        } => {
            #[derive(Deserialize)]
            struct IcuReq {
                id: String,
                message: String,
            }
            #[derive(Serialize)]
            struct IcuRes {
                id: String,
                ok: bool,
                placeholders: Vec<Placeholder>,
                error: Option<String>,
            }
            let raw = if let Some(bp) = batch {
                fs::read_to_string(bp)?
            } else {
                read_input_text(input, stdin)?
            };

            let mut results = Vec::new();
            let non_empty: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
            let is_jsonl = !non_empty.is_empty()
                && non_empty
                    .first()
                    .is_some_and(|l| serde_json::from_str::<IcuReq>(l).is_ok());

            if is_jsonl {
                for line in non_empty {
                    let req: IcuReq = serde_json::from_str(line)?;
                    let placeholders = icu.extract_placeholders(&req.message);
                    match icu.validate_icu(&req.message) {
                        Ok(()) => results.push(IcuRes {
                            id: req.id,
                            ok: true,
                            placeholders,
                            error: None,
                        }),
                        Err(err) => results.push(IcuRes {
                            id: req.id,
                            ok: false,
                            placeholders,
                            error: Some(err.to_string()),
                        }),
                    }
                }
            } else {
                let placeholders = icu.extract_placeholders(&raw);
                match icu.validate_icu(&raw) {
                    Ok(()) => results.push(IcuRes {
                        id: "0".to_string(),
                        ok: true,
                        placeholders,
                        error: None,
                    }),
                    Err(err) => results.push(IcuRes {
                        id: "0".to_string(),
                        ok: false,
                        placeholders,
                        error: Some(err.to_string()),
                    }),
                }
            }

            let out = serde_json::json!({ "results": results });
            println!("{}", serde_json::to_string(&out)?);
            Ok(ExitCode::SUCCESS)
        }
        Commands::IcuPlural {
            locale,
            kind,
            input,
            stdin,
            batch,
            json: _,
        } => {
            if let Some(batch_path) = batch {
                #[derive(Deserialize)]
                struct PluralBatchReq {
                    locale: String,
                    kind: String,
                    values: Vec<serde_json::Value>,
                }
                let raw = fs::read_to_string(&batch_path)?;
                let mut results = Vec::new();
                for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                    let req: PluralBatchReq = serde_json::from_str(line)?;
                    let loc = LocaleId::parse(&req.locale)?;
                    let ordinal = req.kind.eq_ignore_ascii_case("ordinal");
                    let cases = eval_plural_values(&icu, &loc, ordinal, &req.values)?;
                    results.push(serde_json::json!({
                        "locale": req.locale,
                        "kind": if ordinal { "ordinal" } else { "cardinal" },
                        "cases": cases
                    }));
                }
                println!(
                    "{}",
                    serde_json::to_string(&serde_json::json!({ "results": results }))?
                );
            } else {
                let loc = LocaleId::parse(&locale)?;
                let ordinal = kind.eq_ignore_ascii_case("ordinal");
                let raw = read_input_text(input, stdin)?;
                let parsed: serde_json::Value = serde_json::from_str(&raw)?;
                let values = if let Some(arr) = parsed.as_array() {
                    arr.clone()
                } else if let Some(arr) = parsed.get("values").and_then(|v| v.as_array()) {
                    arr.clone()
                } else {
                    return Err(BifolioError::InvalidArgument(
                        "expected JSON array of numbers or {\"values\": [...]}".into(),
                    ));
                };
                let results = eval_plural_values(&icu, &loc, ordinal, &values)?;
                let out = serde_json::json!({
                    "locale": loc.canonical(),
                    "kind": if ordinal { "ordinal" } else { "cardinal" },
                    "results": results
                });
                println!("{}", serde_json::to_string(&out)?);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::FtlParse {
            file,
            batch,
            json: _,
        } => {
            if let Some(batch_path) = batch {
                #[derive(Deserialize)]
                struct FtlReq {
                    id: String,
                    path: Option<PathBuf>,
                    source: Option<String>,
                }
                let raw = fs::read_to_string(&batch_path)?;
                let mut results = Vec::new();
                for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                    let req: FtlReq = serde_json::from_str(line)?;
                    let src = match (req.source, req.path) {
                        (Some(s), _) => s,
                        (None, Some(p)) => fs::read_to_string(p)?,
                        (None, None) => String::new(),
                    };
                    let summary = parse_ftl_summary(&src);
                    results.push(serde_json::json!({
                        "id": req.id,
                        "ok": summary.ok,
                        "messages": summary.messages,
                        "terms": summary.terms,
                        "diagnostics": summary.diagnostics
                    }));
                }
                println!(
                    "{}",
                    serde_json::to_string(&serde_json::json!({ "results": results }))?
                );
            } else if let Some(path) = file {
                let src = fs::read_to_string(&path)?;
                let summary = parse_ftl_summary(&src);
                let out = serde_json::json!({
                    "ok": summary.ok,
                    "file": path.display().to_string(),
                    "messages": summary.messages,
                    "terms": summary.terms,
                    "diagnostics": summary.diagnostics
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                return Err(BifolioError::InvalidArgument(
                    "provide either <file> or --batch <jsonl>".into(),
                ));
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::TmImport { tmx, db, json } => {
            if let Some(code) = check_command_gate(licence_arg, "tm-import", Feature::Tm, json)? {
                return Ok(code);
            }
            let t0 = Instant::now();
            let raw = fs::read_to_string(&tmx)?;
            let units = parse_tmx_units(&raw)?;
            let mut store = SqliteTmStore::open(&db)?;
            let imported = store.insert_batch(&units)?;
            let total = store.count()?;
            if json {
                let out = serde_json::json!({
                    "ok": true,
                    "db": db.display().to_string(),
                    "imported": imported,
                    "total": total,
                    "elapsed_ms": t0.elapsed().as_secs_f64() * 1000.0
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::TmExport {
            db,
            output,
            source,
            target,
            json,
        } => {
            if let Some(code) = check_command_gate(licence_arg, "tm-export", Feature::Tm, json)? {
                return Ok(code);
            }
            let store = SqliteTmStore::open(&db)?;
            let src_loc = source.as_deref().map(LocaleId::parse).transpose()?;
            let trg_loc = target.as_deref().map(LocaleId::parse).transpose()?;
            let units = store.export_units(src_loc.as_ref(), trg_loc.as_ref())?;
            let header_src = src_loc
                .or_else(|| units.first().map(|u| u.source_locale.clone()))
                .unwrap_or(LocaleId::parse("en")?);
            let tmx_str = emit_tmx_units(&units, &header_src);
            if let Some(parent) = output.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(&output, tmx_str)?;
            if json {
                let out = serde_json::json!({
                    "ok": true,
                    "db": db.display().to_string(),
                    "output": output.display().to_string(),
                    "exported": units.len()
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::TmQuery {
            db,
            source,
            target,
            text,
            batch,
            min_score,
            limit,
            json,
        } => {
            if let Some(code) = check_command_gate(licence_arg, "tm-query", Feature::Tm, json)? {
                return Ok(code);
            }
            let store = SqliteTmStore::open(&db)?;
            let src_loc = LocaleId::parse(&source)?;
            let trg_loc = LocaleId::parse(&target)?;
            if let Some(batch_path) = batch {
                #[derive(Deserialize)]
                struct QueryReq {
                    id: String,
                    text: String,
                }
                let raw = fs::read_to_string(&batch_path)?;
                let reqs: Vec<QueryReq> = raw
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(serde_json::from_str)
                    .collect::<std::result::Result<_, _>>()?;
                let t0 = Instant::now();
                let mut results = Vec::with_capacity(reqs.len());
                for req in &reqs {
                    let q = TmQuery {
                        source: RichText::plain(req.text.clone()),
                        source_locale: src_loc.clone(),
                        target_locale: trg_loc.clone(),
                        prev_context: None,
                        next_context: None,
                        key_context: None,
                        min_score,
                        max_results: limit,
                        domain: None,
                    };
                    let matches = store.query(&q)?;
                    results.push(serde_json::json!({
                        "id": req.id,
                        "query": req.text,
                        "matches": matches
                    }));
                }
                let secs = t0.elapsed().as_secs_f64();
                let qps = if secs > 0.0 {
                    reqs.len() as f64 / secs
                } else {
                    0.0
                };
                let out = serde_json::json!({
                    "results": results,
                    "total_queries": reqs.len(),
                    "elapsed_ms": secs * 1000.0,
                    "qps": qps
                });
                println!("{}", serde_json::to_string(&out)?);
            } else {
                let q_text = text.unwrap_or_default();
                let t0 = Instant::now();
                let q = TmQuery {
                    source: RichText::plain(q_text.clone()),
                    source_locale: src_loc,
                    target_locale: trg_loc,
                    prev_context: None,
                    next_context: None,
                    key_context: None,
                    min_score,
                    max_results: limit,
                    domain: None,
                };
                let matches = store.query(&q)?;
                let out = serde_json::json!({
                    "query": q_text,
                    "matches": matches,
                    "elapsed_ms": t0.elapsed().as_secs_f64() * 1000.0
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::TmAnalyze {
            file,
            db,
            format,
            min_score,
            json,
        } => {
            if let Some(code) = check_command_gate(licence_arg, "tm-analyze", Feature::Tm, json)? {
                return Ok(code);
            }
            let store = SqliteTmStore::open(&db)?;
            let bytes = fs::read(&file)?;
            let fmt = resolve_format(&format, &file, Some(&bytes))?;
            let doc = codec.parse(&bytes, fmt)?;
            let report = store.leverage(&doc, min_score)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(ExitCode::SUCCESS)
        }
        Commands::Lqa {
            file,
            glossary,
            format,
            sarif,
            batch,
            json,
        } => {
            if sarif.is_some() || batch.is_some() {
                let cmd_label = match (batch.is_some(), sarif.is_some()) {
                    (true, true) => "lqa --batch --sarif",
                    (true, false) => "lqa --batch",
                    (false, true) => "lqa --sarif",
                    _ => "lqa",
                };
                if let Some(code) = check_command_gate(licence_arg, cmd_label, Feature::Lqa, json)?
                {
                    return Ok(code);
                }
            }
            let gloss: Option<Glossary> = match glossary {
                Some(ref gp) => Some(parse_tbx_glossary(&fs::read_to_string(gp)?)?),
                None => None,
            };
            let cfg = LqaConfig::default();

            if let Some(batch_path) = batch {
                #[derive(Deserialize)]
                struct LqaCase {
                    id: String,
                    file: Option<PathBuf>,
                    format: Option<String>,
                    source_locale: Option<String>,
                    target_locale: Option<String>,
                    source: Option<String>,
                    target: Option<String>,
                    max_length: Option<usize>,
                    key: Option<String>,
                }
                let t0 = Instant::now();
                let raw = fs::read_to_string(&batch_path)?;
                let mut results = Vec::new();
                let mut sarif_results = Vec::new();
                let mut sarif_rules = Vec::new();
                let mut seen_rule_ids = std::collections::BTreeSet::new();
                for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                    let case: LqaCase = serde_json::from_str(line)?;
                    let artifact_uri = case
                        .file
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| case.id.clone());
                    let doc = if let Some(fp) = case.file {
                        let bytes = fs::read(&fp)?;
                        let fmt = resolve_format(
                            case.format.as_deref().unwrap_or("auto"),
                            &fp,
                            Some(&bytes),
                        )?;
                        codec.parse(&bytes, fmt)?
                    } else {
                        let src_loc =
                            LocaleId::parse(case.source_locale.as_deref().unwrap_or("en"))?;
                        let trg_loc =
                            LocaleId::parse(case.target_locale.as_deref().unwrap_or("de"))?;
                        Document {
                            id: case.id.clone(),
                            source_format: SourceFormat::Xliff21,
                            source_locale: src_loc,
                            target_locale: Some(trg_loc),
                            files: vec![FileUnit {
                                id: "f1".to_string(),
                                original_path: case.id.clone(),
                                source_locale: None,
                                target_locale: None,
                                units: vec![TranslationUnit {
                                    id: "u1".to_string(),
                                    key: case.key,
                                    context: None,
                                    segments: vec![Segment {
                                        id: "s1".to_string(),
                                        unit_id: Some("u1".to_string()),
                                        source: RichText::plain(case.source.unwrap_or_default()),
                                        target: case.target.map(RichText::plain),
                                        state: SegmentState::Translated,
                                        sub_state: None,
                                        locked: false,
                                        approved: false,
                                        match_origin: None,
                                        match_score: None,
                                        notes: Vec::new(),
                                        metadata: BTreeMap::new(),
                                    }],
                                    notes: Vec::new(),
                                    plurals: None,
                                    max_length: case.max_length,
                                    max_width_px: None,
                                    translate: true,
                                    metadata: BTreeMap::new(),
                                }],
                                skeleton: None,
                                metadata: BTreeMap::new(),
                            }],
                            skeleton: None,
                            metadata: BTreeMap::new(),
                        }
                    };
                    let report = lqa.check(&doc, &cfg, gloss.as_ref())?;
                    if sarif.is_some() {
                        let sr = lqa.to_sarif(&report, &artifact_uri);
                        if let Some(run) = sr.runs.into_iter().next() {
                            for rule in run.tool.driver.rules {
                                if seen_rule_ids.insert(rule.id.clone()) {
                                    sarif_rules.push(rule);
                                }
                            }
                            sarif_results.extend(run.results);
                        }
                    }
                    results.push(serde_json::json!({
                        "id": case.id,
                        "report": report
                    }));
                }
                if let Some(sarif_path) = sarif {
                    let mut sarif_doc = lqa.to_sarif(
                        &bifolio_core::LqaReport {
                            document_id: "batch".to_string(),
                            source_locale: LocaleId::parse("en")?,
                            target_locale: None,
                            checked_segments: results.len(),
                            checked_words: 0,
                            issues: Vec::new(),
                            counts_by_severity: BTreeMap::new(),
                            counts_by_category: BTreeMap::new(),
                            mqm_score: 100.0,
                            passed: true,
                        },
                        "batch",
                    );
                    if let Some(run) = sarif_doc.runs.first_mut() {
                        run.tool.driver.rules = sarif_rules;
                        run.results = sarif_results;
                    }
                    if let Some(parent) = sarif_path.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(&sarif_path, serde_json::to_string_pretty(&sarif_doc)?)?;
                }
                let out = serde_json::json!({
                    "results": results,
                    "total_cases": results.len(),
                    "elapsed_ms": t0.elapsed().as_secs_f64() * 1000.0
                });
                println!("{}", serde_json::to_string(&out)?);
                return Ok(ExitCode::SUCCESS);
            }

            let file_path = file.ok_or_else(|| {
                BifolioError::InvalidArgument("provide <file> or --batch <jsonl>".into())
            })?;
            let bytes = fs::read(&file_path)?;
            let fmt = resolve_format(&format, &file_path, Some(&bytes))?;
            let doc = codec.parse(&bytes, fmt)?;
            let report = lqa.check(&doc, &cfg, gloss.as_ref())?;
            if let Some(sarif_path) = sarif {
                let sarif_report = lqa.to_sarif(&report, &file_path.display().to_string());
                if let Some(parent) = sarif_path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&sarif_path, serde_json::to_string_pretty(&sarif_report)?)?;
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "passed={} mqm={:.1} issues={}",
                    report.passed,
                    report.mqm_score,
                    report.issues.len()
                );
            }
            Ok(if report.passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            })
        }
        Commands::Pipeline {
            input_dir,
            tm,
            out,
            glossary,
            locale,
            sarif,
            json,
        } => {
            if let Some(code) = check_command_gate(licence_arg, "pipeline", Feature::Lqa, json)? {
                return Ok(code);
            }
            let t0 = Instant::now();
            fs::create_dir_all(&out)?;

            let mut store = if tm
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("tmx"))
            {
                let mut s = SqliteTmStore::open_in_memory()?;
                let tmx_units = parse_tmx_units(&fs::read_to_string(&tm)?)?;
                s.insert_batch(&tmx_units)?;
                s
            } else {
                SqliteTmStore::open(&tm)?
            };
            let tm_units = store.count()?;

            let gloss: Option<Glossary> = match glossary {
                Some(ref gp) => Some(parse_tbx_glossary(&fs::read_to_string(gp)?)?),
                None => None,
            };
            let target_override = locale.as_deref().map(LocaleId::parse).transpose()?;

            let mut discovered = Vec::new();
            collect_files(&input_dir, &mut discovered)?;
            discovered.sort();

            let cfg = LqaConfig::default();
            let mut total_segments = 0usize;
            let mut pretranslated_segments = 0usize;
            let mut lqa_issues = 0usize;
            let mut lqa_critical_or_error = 0usize;
            let mut file_summaries = Vec::new();
            let mut all_sarif_results = Vec::new();

            for path in discovered {
                let path_str = path.display().to_string();
                if matches!(
                    SourceFormat::from_path_hint(&path_str),
                    None | Some(SourceFormat::Tmx14b | SourceFormat::TbxV3)
                ) {
                    continue;
                }
                let bytes = fs::read(&path)?;
                let Some(fmt) = SourceFormat::detect(&path_str, &bytes) else {
                    continue;
                };
                let mut doc = codec.parse(&bytes, fmt)?;
                if let Some(ref tl) = target_override {
                    doc.target_locale = Some(tl.clone());
                }

                // 1. SRX segmentation check + TM pre-translation on untranslated segments
                let target_loc = doc
                    .target_locale
                    .clone()
                    .unwrap_or_else(|| doc.source_locale.clone());
                for file in &mut doc.files {
                    for unit in &mut file.units {
                        for seg in &mut unit.segments {
                            let _ = segmenter.segment(&seg.source.plain_text(), &doc.source_locale);
                            if seg.target.as_ref().is_none_or(RichText::is_empty) {
                                let src_plain = seg.source.plain_text();
                                let q = TmQuery {
                                    source: seg.source.clone(),
                                    source_locale: doc.source_locale.clone(),
                                    target_locale: target_loc.clone(),
                                    prev_context: None,
                                    next_context: None,
                                    key_context: unit.key.clone(),
                                    min_score: 95,
                                    max_results: 1,
                                    domain: None,
                                };
                                if let Some(best) = store.query(&q)?.into_iter().next()
                                    && is_safe_pretranslation(
                                        &icu,
                                        fmt,
                                        &src_plain,
                                        &best.target.plain_text(),
                                    )
                                {
                                    seg.target = Some(best.target);
                                    seg.match_origin = Some(MatchOrigin::Tm);
                                    seg.match_score = Some(best.score);
                                    seg.state = SegmentState::Translated;
                                    pretranslated_segments += 1;
                                }
                            }
                        }
                    }
                }

                let lev = store.leverage(&doc, 50)?;
                let report = lqa.check(&doc, &cfg, gloss.as_ref())?;
                lqa_issues += report.issues.len();
                lqa_critical_or_error += report
                    .issues
                    .iter()
                    .filter(|i| matches!(i.severity, LqaSeverity::Critical | LqaSeverity::Error))
                    .count();

                let rel = path.strip_prefix(&input_dir).unwrap_or(&path);
                let out_path = out.join(rel);
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let emitted = codec.emit(&doc, fmt)?;
                fs::write(&out_path, emitted)?;

                if sarif.is_some() {
                    let sr = lqa.to_sarif(&report, &rel.display().to_string());
                    if let Some(run) = sr.runs.into_iter().next() {
                        all_sarif_results.extend(run.results);
                    }
                }

                let segs = doc.total_segments();
                total_segments += segs;
                file_summaries.push(serde_json::json!({
                    "input": rel.display().to_string(),
                    "output": out_path.display().to_string(),
                    "format": fmt,
                    "segments": segs,
                    "lqa_passed": report.passed,
                    "issues": report.issues.len(),
                    "leverage_savings_pct": lev.estimated_savings_pct
                }));
            }

            if let Some(sarif_path) = sarif {
                let mut sarif_doc = lqa.to_sarif(
                    &bifolio_core::LqaReport {
                        document_id: "pipeline".to_string(),
                        source_locale: LocaleId::parse("en")?,
                        target_locale: target_override,
                        checked_segments: total_segments,
                        checked_words: 0,
                        issues: Vec::new(),
                        counts_by_severity: BTreeMap::new(),
                        counts_by_category: BTreeMap::new(),
                        mqm_score: 100.0,
                        passed: lqa_critical_or_error == 0,
                    },
                    "pipeline",
                );
                if let Some(run) = sarif_doc.runs.first_mut() {
                    run.results = all_sarif_results;
                }
                fs::write(&sarif_path, serde_json::to_string_pretty(&sarif_doc)?)?;
            }

            // Keep `store` mutable borrow clean in case future pre-save commits back to TM
            let _ = &mut store;

            let summary = serde_json::json!({
                "ok": true,
                "files_processed": file_summaries.len(),
                "total_segments": total_segments,
                "tm_units": tm_units,
                "pretranslated_segments": pretranslated_segments,
                "lqa_issues": lqa_issues,
                "lqa_critical_or_error": lqa_critical_or_error,
                "elapsed_ms": t0.elapsed().as_secs_f64() * 1000.0,
                "files": file_summaries
            });
            if json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                println!(
                    "pipeline ok: files={} segments={} pretranslated={} lqa_issues={}",
                    file_summaries.len(),
                    total_segments,
                    pretranslated_segments,
                    lqa_issues
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Licence { action } => {
            let verifier = Ed25519LicenceVerifier::default();
            match action {
                LicenceAction::Verify { key, now, json } => {
                    let (token, _) = resolve_key_or_file(&key)?;
                    let ts = now.unwrap_or_else(|| Utc::now().to_rfc3339());
                    let status = verifier.verify(&token, &ts);
                    let valid = matches!(
                        status,
                        LicenceStatus::Valid(_)
                            | LicenceStatus::Expired {
                                grace_days_remaining: 1..,
                                ..
                            }
                    );
                    if json {
                        println!("{}", serde_json::to_string_pretty(&status)?);
                    } else {
                        println!("{status:?}");
                    }
                    Ok(if valid {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::from(2)
                    })
                }
                LicenceAction::Status { key, json } => {
                    let explicit = key.as_deref().or(licence_arg);
                    let loaded = load_licence_key(explicit)?;
                    let status = match loaded {
                        Some(l) => verifier.verify(&l.token, &Utc::now().to_rfc3339()),
                        None => LicenceStatus::Missing,
                    };
                    if json {
                        println!("{}", serde_json::to_string_pretty(&status)?);
                    } else {
                        println!("{status:?}");
                    }
                    Ok(ExitCode::SUCCESS)
                }
            }
        }
        Commands::Diff {
            base,
            head,
            format,
            markdown,
            json,
        } => {
            if let Some(code) = check_command_gate(licence_arg, "diff", Feature::Lqa, json)? {
                return Ok(code);
            }
            let base_bytes = fs::read(&base)?;
            let head_bytes = fs::read(&head)?;
            let fmt_b = resolve_format(&format, &base, Some(&base_bytes))?;
            let fmt_h = resolve_format(&format, &head, Some(&head_bytes))?;
            let base_doc = codec.parse(&base_bytes, fmt_b)?;
            let head_doc = codec.parse(&head_bytes, fmt_h)?;
            let diff = semantic_diff(
                &base_doc,
                &head_doc,
                &base.display().to_string(),
                &head.display().to_string(),
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&diff)?);
            } else if markdown {
                println!("{}", diff.render_pr_markdown());
            } else {
                println!(
                    "entries={} added={} removed={} mod_source={} mod_target={} words_delta={}",
                    diff.entries.len(),
                    diff.added_count,
                    diff.removed_count,
                    diff.modified_source_count,
                    diff.modified_target_count,
                    diff.word_delta.source_words_net
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Align {
            source_file,
            target_file,
            source,
            target,
            output,
            json,
        } => {
            if let Some(code) = check_command_gate(licence_arg, "align", Feature::Migration, json)?
            {
                return Ok(code);
            }
            let src_text = fs::read_to_string(&source_file)?;
            let trg_text = fs::read_to_string(&target_file)?;
            let src_loc = LocaleId::parse(&source)?;
            let trg_loc = LocaleId::parse(&target)?;
            let res = align_parallel_texts(
                &src_text,
                &trg_text,
                &src_loc,
                &trg_loc,
                &AlignConfig::default(),
            )?;
            if let Some(ref out_tmx) = output {
                if let Some(parent) = out_tmx.parent()
                    && !parent.as_os_str().is_empty()
                {
                    fs::create_dir_all(parent)?;
                }
                fs::write(out_tmx, emit_tmx_units(&res.tm_units, &src_loc))?;
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&res)?);
            } else {
                println!(
                    "aligned pairs={} tm_units={} mean_confidence={:.3}",
                    res.pairs.len(),
                    res.tm_units.len(),
                    res.mean_confidence
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::Migrate {
            input,
            from,
            output,
            source,
            json,
        } => {
            if let Some(code) =
                check_command_gate(licence_arg, "migrate", Feature::Migration, json)?
            {
                return Ok(code);
            }
            let kind = from.trim().to_ascii_lowercase();
            match kind.as_str() {
                "sdlxliff" | "mqxliff" => {
                    let bytes = fs::read(&input)?;
                    let doc = if kind == "sdlxliff" {
                        parse_sdlxliff(&bytes)?
                    } else {
                        parse_mqxliff(&bytes)?
                    };
                    let out_bytes = codec.emit(&doc, SourceFormat::Xliff21)?;
                    if let Some(parent) = output.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(&output, out_bytes)?;
                    if json {
                        let out = serde_json::json!({
                            "ok": true,
                            "from": kind,
                            "input": input.display().to_string(),
                            "output": output.display().to_string(),
                            "segments": doc.total_segments()
                        });
                        println!("{}", serde_json::to_string_pretty(&out)?);
                    }
                    Ok(ExitCode::SUCCESS)
                }
                "lokalise" => {
                    let raw = fs::read_to_string(&input)?;
                    let default_src = source.as_deref().map(LocaleId::parse).transpose()?;
                    let bundle = import_lokalise_json(&raw, default_src.as_ref())?;
                    fs::create_dir_all(&output)?;
                    fs::write(
                        output.join("bifolio.toml"),
                        emit_bifolio_toml(&bundle.manifest),
                    )?;
                    for (idx, doc) in bundle.documents.iter().enumerate() {
                        let lang = doc
                            .target_locale
                            .as_ref()
                            .map(LocaleId::canonical)
                            .unwrap_or_else(|| format!("doc_{idx}"));
                        let xlf = codec.emit(doc, SourceFormat::Xliff21)?;
                        fs::write(output.join(format!("{lang}.xlf")), xlf)?;
                    }
                    if json {
                        println!("{}", serde_json::to_string_pretty(&bundle.report)?);
                    }
                    Ok(ExitCode::SUCCESS)
                }
                "crowdin" => {
                    let yml_path = if input.is_dir() {
                        input.join("crowdin.yml")
                    } else {
                        input.clone()
                    };
                    let base_dir = yml_path
                        .parent()
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|| PathBuf::from("."));
                    let yml_text = fs::read_to_string(&yml_path)?;
                    let mut files_map = BTreeMap::new();
                    let mut all_paths = Vec::new();
                    collect_files(&base_dir, &mut all_paths)?;
                    for fp in all_paths {
                        if fp == yml_path {
                            continue;
                        }
                        if let Ok(rel) = fp.strip_prefix(&base_dir)
                            && let Ok(content) = fs::read_to_string(&fp)
                        {
                            files_map.insert(rel.display().to_string(), content);
                        }
                    }
                    let src_loc = LocaleId::parse(source.as_deref().unwrap_or("en"))?;
                    let bundle = import_crowdin_bundle(
                        &yml_text,
                        &files_map,
                        &src_loc,
                        &[],
                        "migrated-crowdin",
                    )?;
                    fs::create_dir_all(&output)?;
                    fs::write(
                        output.join("bifolio.toml"),
                        emit_bifolio_toml(&bundle.manifest),
                    )?;
                    for (idx, doc) in bundle.documents.iter().enumerate() {
                        let lang = doc
                            .target_locale
                            .as_ref()
                            .map(LocaleId::canonical)
                            .unwrap_or_else(|| format!("doc_{idx}"));
                        let xlf = codec.emit(doc, SourceFormat::Xliff21)?;
                        fs::write(output.join(format!("{lang}.xlf")), xlf)?;
                    }
                    if json {
                        println!("{}", serde_json::to_string_pretty(&bundle.report)?);
                    }
                    Ok(ExitCode::SUCCESS)
                }
                other => Err(BifolioError::UnsupportedFormat(format!(
                    "unsupported migration source '{other}' (expected sdlxliff, mqxliff, lokalise, crowdin)"
                ))),
            }
        }
        Commands::ReviewPack {
            file,
            output,
            format,
            kind,
            base,
            reimport,
            json,
        } => {
            if let Some(code) = check_command_gate(licence_arg, "review-pack", Feature::Lqa, json)?
            {
                return Ok(code);
            }
            let bytes = fs::read(&file)?;
            let fmt = resolve_format(&format, &file, Some(&bytes))?;
            let doc = codec.parse(&bytes, fmt)?;
            if let Some(parent) = output.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            if let Some(sheet_path) = reimport {
                let sheet_text = fs::read_to_string(&sheet_path)?;
                let is_csv = sheet_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
                    || kind.eq_ignore_ascii_case("csv");
                let report = if is_csv {
                    reimport_csv(&doc, &sheet_text, &ReimportOptions::default())?
                } else {
                    reimport_tsv(&doc, &sheet_text, &ReimportOptions::default())?
                };
                let out_bytes = codec.emit(&report.document, fmt)?;
                fs::write(&output, out_bytes)?;
                if json {
                    let out = serde_json::json!({
                        "ok": true,
                        "output": output.display().to_string(),
                        "total_rows": report.total_rows,
                        "updated_segments": report.updated_segments,
                        "reviewed_segments": report.reviewed_segments,
                        "skipped_locked": report.skipped_locked
                    });
                    println!("{}", serde_json::to_string_pretty(&out)?);
                }
            } else {
                let diff_opt = match base {
                    Some(ref bp) => {
                        let base_doc = codec.parse(&fs::read(bp)?, fmt)?;
                        Some(semantic_diff(
                            &base_doc,
                            &doc,
                            &bp.display().to_string(),
                            &file.display().to_string(),
                        )?)
                    }
                    None => None,
                };
                let opts = ReviewPackOptions::default();
                let rendered = match kind.trim().to_ascii_lowercase().as_str() {
                    "tsv" => export_tsv(&doc, &opts),
                    "csv" => export_csv(&doc, &opts),
                    _ => export_html_review_pack(&doc, diff_opt.as_ref(), &opts),
                };
                fs::write(&output, rendered)?;
                if json {
                    let out = serde_json::json!({
                        "ok": true,
                        "kind": kind,
                        "output": output.display().to_string(),
                        "segments": doc.total_segments()
                    });
                    println!("{}", serde_json::to_string_pretty(&out)?);
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Commands::SyncPlan {
            manifest,
            root,
            markdown,
            json,
        } => {
            if let Some(code) = check_command_gate(licence_arg, "sync-plan", Feature::Lqa, json)? {
                return Ok(code);
            }
            let manifest_text = fs::read_to_string(&manifest)?;
            let parsed = parse_bifolio_toml(&manifest_text)?;
            let root_dir = root.unwrap_or_else(|| {
                manifest
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from("."))
            });
            let mut source_docs = Vec::new();
            let mut target_docs: BTreeMap<LocaleId, Vec<Document>> = BTreeMap::new();
            let mut all_files = Vec::new();
            if root_dir.is_dir() {
                collect_files(&root_dir, &mut all_files)?;
            }
            for mapping in &parsed.files {
                let src_candidate = root_dir.join(&mapping.source);
                if src_candidate.is_file()
                    && SourceFormat::from_path_hint(&mapping.source).is_some()
                    && let bytes = fs::read(&src_candidate)?
                    && let Some(fmt) = SourceFormat::detect(&mapping.source, &bytes)
                {
                    let mut sdoc = codec.parse(&bytes, fmt)?;
                    sdoc.source_locale = parsed.project.source_locale.clone();
                    source_docs.push(sdoc);
                }
                for loc in &parsed.project.target_locales {
                    let resolved = resolve_target_path(&mapping.target, &mapping.source, loc);
                    let trg_candidate = root_dir.join(&resolved);
                    if trg_candidate.is_file()
                        && SourceFormat::from_path_hint(&resolved).is_some()
                        && let bytes = fs::read(&trg_candidate)?
                        && let Some(fmt) = SourceFormat::detect(&resolved, &bytes)
                    {
                        let mut tdoc = codec.parse(&bytes, fmt)?;
                        tdoc.target_locale = Some(loc.clone());
                        target_docs.entry(loc.clone()).or_default().push(tdoc);
                    }
                }
            }
            let plan = plan_sync(&parsed, &source_docs, &target_docs, None)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&plan)?);
            } else if markdown {
                println!("{}", plan.render_summary_markdown());
            } else {
                println!(
                    "project={} coverage={:.1}% missing={} stale={} ci_passed={}",
                    plan.project_name,
                    plan.overall_coverage_pct,
                    plan.total_missing_segments,
                    plan.total_stale_segments,
                    plan.ci_passed
                );
            }
            Ok(if plan.ci_passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            })
        }
    }
}

fn check_command_gate(
    licence_arg: Option<&str>,
    command_name: &str,
    feature: Feature,
    json: bool,
) -> Result<Option<ExitCode>> {
    let verifier = Ed25519LicenceVerifier::default();
    let loaded = load_licence_key(licence_arg)?;
    let status = match loaded {
        Some(l) => verifier.verify(&l.token, &Utc::now().to_rfc3339()),
        None => LicenceStatus::Missing,
    };

    if check_feature(status.effective_tier(), feature).is_ok() {
        return Ok(None);
    }

    let required_tier = feature.required_tier();
    let required_plan = match required_tier {
        LicenceTier::Pro => format!("Pro Seat — £{}/yr", annual_price_gbp(required_tier)),
        LicenceTier::Team => format!("Team — £{}/yr", annual_price_gbp(required_tier)),
        LicenceTier::Site => format!("Site — £{}/yr", annual_price_gbp(required_tier)),
        LicenceTier::Free => "Free".to_string(),
    };

    let status_detail = match &status {
        LicenceStatus::Missing => "no licence key found".to_string(),
        LicenceStatus::InvalidSignature(reason) => format!("invalid licence signature ({reason})"),
        LicenceStatus::Malformed(reason) => format!("malformed licence key ({reason})"),
        LicenceStatus::Expired { claims, .. } => format!(
            "licence {} expired on {} (14-day grace period ended)",
            claims.licence_id, claims.expires_at
        ),
        LicenceStatus::Valid(claims) => format!(
            "active licence {} is on {:?} tier",
            claims.licence_id, claims.tier
        ),
    };

    let plain_msg = format!(
        "bifolio: '{command_name}' requires a Bifolio {required_tier:?} licence ({required_plan}).\n\
         Licence status: {status_detail}.\n\
         Provide an offline Ed25519 licence key via:\n  \
         • CLI flag:  --licence <key-or-file>\n  \
         • Env var:   export {ENV_LICENCE_KEY}=\"BFL1....\"\n  \
         • Key file:  {DEFAULT_LICENCE_DISPLAY_PATH}\n\
         Get a licence at {PRICING_URL}"
    );

    eprintln!("{plain_msg}");
    if json {
        let err_obj = serde_json::json!({
            "ok": false,
            "error": "licence_required",
            "exit_code": LICENCE_REQUIRED_EXIT_CODE,
            "command": command_name,
            "feature": feature.as_str(),
            "required_tier": format!("{required_tier:?}").to_ascii_lowercase(),
            "required_plan": required_plan,
            "licence_status": status,
            "message": plain_msg,
            "pricing_url": PRICING_URL,
            "how_to_activate": [
                "--licence <key-or-file>",
                format!("{ENV_LICENCE_KEY}=<key>"),
                DEFAULT_LICENCE_DISPLAY_PATH,
            ]
        });
        println!("{}", serde_json::to_string_pretty(&err_obj)?);
    }

    Ok(Some(ExitCode::from(LICENCE_REQUIRED_EXIT_CODE)))
}

fn eval_plural_values(
    icu: &DefaultIcuEngine,
    locale: &LocaleId,
    ordinal: bool,
    values: &[serde_json::Value],
) -> Result<Vec<serde_json::Value>> {
    let mut out = Vec::with_capacity(values.len());
    for v in values {
        let raw_str = match v {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            other => other.to_string(),
        };
        let cat = icu.plural_category_str(locale, &raw_str, ordinal)?;
        out.push(serde_json::json!({
            "n": raw_str,
            "category": cat.as_str()
        }));
    }
    Ok(out)
}

fn read_input_text(input: Option<PathBuf>, stdin: bool) -> Result<String> {
    if let Some(path) = input {
        Ok(fs::read_to_string(path)?)
    } else if stdin {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        Ok(buf)
    } else {
        Err(BifolioError::InvalidArgument(
            "provide either --input <file> or --stdin".into(),
        ))
    }
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn is_safe_pretranslation(icu: &DefaultIcuEngine, fmt: SourceFormat, src: &str, trg: &str) -> bool {
    if trg.trim().is_empty() {
        return false;
    }
    let src_ph: Vec<String> = icu
        .extract_placeholders(src)
        .into_iter()
        .map(|p| p.raw)
        .collect();
    let trg_ph: Vec<String> = icu
        .extract_placeholders(trg)
        .into_iter()
        .map(|p| p.raw)
        .collect();
    if src_ph != trg_ph {
        return false;
    }
    if matches!(fmt, SourceFormat::GettextPo | SourceFormat::GettextPot) {
        if src.starts_with('\n') != trg.starts_with('\n')
            || src.ends_with('\n') != trg.ends_with('\n')
        {
            return false;
        }
        // Guard against stray single `%` that could break `c-format` msgfmt checks.
        if src.contains('%') || trg.contains('%') {
            let src_pct: usize = src.bytes().filter(|&b| b == b'%').count();
            let trg_pct: usize = trg.bytes().filter(|&b| b == b'%').count();
            if src_pct != trg_pct {
                return false;
            }
        }
    }
    !(matches!(fmt, SourceFormat::FluentFtl)
        && (trg.contains('\n')
            || trg.contains('{') != src.contains('{')
            || trg.contains('}') != src.contains('}')))
}

fn detect_format(path: &str, content: Option<&[u8]>) -> Option<SourceFormat> {
    match content {
        Some(content) => SourceFormat::detect(path, content),
        None => SourceFormat::from_path_hint(path),
    }
}

/// Resolve `--format`. For "auto", `content` settles which XLIFF version an `.xlf` file holds;
/// pass `None` for a file that is about to be written.
fn resolve_format(flag: &str, path: &Path, content: Option<&[u8]>) -> Result<SourceFormat> {
    match flag.trim().to_ascii_lowercase().as_str() {
        "auto" => detect_format(&path.display().to_string(), content)
            .ok_or_else(|| BifolioError::UnsupportedFormat(path.display().to_string())),
        "xliff2" | "xliff21" | "xlf2" => Ok(SourceFormat::Xliff21),
        "xliff20" => Ok(SourceFormat::Xliff20),
        "xliff12" | "xlf12" => Ok(SourceFormat::Xliff12),
        "sdlxliff" => Ok(SourceFormat::SdlXliff),
        "mqxliff" => Ok(SourceFormat::MqXliff),
        "po" => Ok(SourceFormat::GettextPo),
        "pot" => Ok(SourceFormat::GettextPot),
        "ftl" | "fluent" => Ok(SourceFormat::FluentFtl),
        "android" | "android_xml" => Ok(SourceFormat::AndroidXml),
        "strings" | "apple_strings" => Ok(SourceFormat::AppleStrings),
        "xcstrings" => Ok(SourceFormat::AppleXcstrings),
        "json" => Ok(SourceFormat::JsonNested),
        "json_flat" => Ok(SourceFormat::JsonFlat),
        "i18next" => Ok(SourceFormat::I18nextJson),
        "arb" => Ok(SourceFormat::FlutterArb),
        "yaml" | "yml" => Ok(SourceFormat::Yaml),
        "properties" => Ok(SourceFormat::JavaProperties),
        "tmx" => Ok(SourceFormat::Tmx14b),
        "tbx" => Ok(SourceFormat::TbxV3),
        other => Err(BifolioError::UnsupportedFormat(other.to_string())),
    }
}
