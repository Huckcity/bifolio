use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use bifolio_core::{LicenceClaims, LicenceTier};
use bifolio_licence::{DEV_KEY_ID, default_features_for_tier, parse_signing_key_hex, sign_licence};
use chrono::{Duration, Utc};

const BIFOLIO_BIN: &str = env!("CARGO_BIN_EXE_bifolio");

const SAMPLE_XLF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en" trgLang="de">
  <file id="f1">
    <unit id="u1">
      <segment id="s1">
        <source>Save changes</source>
        <target>Änderungen speichern</target>
      </segment>
    </unit>
  </file>
</xliff>
"#;

const SAMPLE_XLF_V2: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en" trgLang="de">
  <file id="f1">
    <unit id="u1">
      <segment id="s1">
        <source>Save all changes</source>
        <target>Alle Änderungen speichern</target>
      </segment>
    </unit>
  </file>
</xliff>
"#;

const SAMPLE_TMX: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<tmx version="1.4">
  <header creationtool="bifolio-test" creationtoolversion="0.2.0" datatype="plaintext" segtype="sentence" adminlang="en" srclang="en" o-tmf="unknown"/>
  <body>
    <tu tuid="1">
      <tuv xml:lang="en"><seg>Save changes</seg></tuv>
      <tuv xml:lang="de"><seg>Änderungen speichern</seg></tuv>
    </tu>
  </body>
</tmx>
"#;

const SAMPLE_SDLXLIFF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" version="1.2">
  <file original="guide.docx" source-language="en-US" target-language="de-DE" datatype="plaintext">
    <body>
      <trans-unit id="tu-1">
        <source>Open settings</source>
        <target>Einstellungen öffnen</target>
      </trans-unit>
    </body>
  </file>
</xliff>
"#;

const SAMPLE_FTL: &str = "welcome = Hello, { $name }!\n";

fn temp_workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "bifolio_cli_gating_{name}_{}_{}",
        std::process::id(),
        Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ));
    fs::create_dir_all(&dir).expect("create temp workspace");
    dir
}

fn mint_dev_token(tier: LicenceTier, issued_offset_days: i64, expires_offset_days: i64) -> String {
    let sk = parse_signing_key_hex(&"00".repeat(32)).expect("dev seed");
    let now = Utc::now();
    let claims = LicenceClaims {
        licence_id: "BFL-2026-TEST-001".to_string(),
        tier,
        holder_email: "qa@example.com".to_string(),
        holder_org: Some("Test Org".to_string()),
        seats: tier.default_seats(),
        issued_at: (now + Duration::days(issued_offset_days)).to_rfc3339(),
        expires_at: (now + Duration::days(expires_offset_days)).to_rfc3339(),
        features: default_features_for_tier(tier),
        key_id: DEV_KEY_ID.to_string(),
    };
    sign_licence(&claims, &sk).expect("sign dev token")
}

fn run_cli(
    home_dir: &Path,
    env_key: Option<&str>,
    args: &[&str],
    stdin_text: Option<&str>,
) -> Output {
    let mut cmd = Command::new(BIFOLIO_BIN);
    cmd.args(args)
        .env("HOME", home_dir)
        .env("USERPROFILE", home_dir)
        .env_remove("BIFOLIO_LICENCE_KEY")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(k) = env_key {
        cmd.env("BIFOLIO_LICENCE_KEY", k);
    }

    if let Some(input) = stdin_text {
        cmd.stdin(Stdio::piped());
        let mut child = cmd.spawn().expect("spawn bifolio");
        {
            use std::io::Write;
            child
                .stdin
                .as_mut()
                .expect("stdin")
                .write_all(input.as_bytes())
                .expect("write stdin");
        }
        child.wait_with_output().expect("wait bifolio")
    } else {
        cmd.output().expect("run bifolio")
    }
}

fn assert_gated_exit_3(output: &Output, expect_json: bool) {
    assert_eq!(
        output.status.code(),
        Some(3),
        "expected exit code 3, got {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Pro Seat — £290/yr"),
        "stderr missing required tier pricing: {stderr}"
    );
    assert!(
        stderr.contains("https://bifolio.io/#pricing"),
        "stderr missing pricing URL: {stderr}"
    );
    assert!(
        stderr.contains("--licence"),
        "stderr missing --licence hint: {stderr}"
    );
    assert!(
        stderr.contains("BIFOLIO_LICENCE_KEY"),
        "stderr missing env var hint: {stderr}"
    );
    assert!(
        stderr.contains("~/.config/bifolio/licence.key"),
        "stderr missing key file hint: {stderr}"
    );

    if expect_json {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let val: serde_json::Value =
            serde_json::from_str(&stdout).expect("stdout must be valid JSON when --json is passed");
        assert_eq!(val["ok"], false);
        assert_eq!(val["error"], "licence_required");
        assert_eq!(val["exit_code"], 3);
        assert_eq!(val["required_tier"], "pro");
        assert_eq!(val["pricing_url"], "https://bifolio.io/#pricing");
    }
}

#[test]
fn unlicensed_free_commands_succeed() {
    let dir = temp_workspace("free");
    let home = dir.join("home");
    fs::create_dir_all(&home).unwrap();

    let xlf = dir.join("sample.xlf");
    let out_xlf = dir.join("extracted.xlf");
    let recon_xlf = dir.join("reconstructed.xlf");
    let rt_xlf = dir.join("roundtrip.xlf");
    let srx_out = dir.join("default.srx");
    let ftl = dir.join("app.ftl");
    fs::write(&xlf, SAMPLE_XLF).unwrap();
    fs::write(&ftl, SAMPLE_FTL).unwrap();

    let xlf_s = xlf.to_str().unwrap();
    let out_xlf_s = out_xlf.to_str().unwrap();
    let recon_xlf_s = recon_xlf.to_str().unwrap();
    let rt_xlf_s = rt_xlf.to_str().unwrap();
    let srx_s = srx_out.to_str().unwrap();
    let ftl_s = ftl.to_str().unwrap();

    for (args, stdin) in [
        (vec!["--version"], None),
        (vec!["inspect", xlf_s, "--json"], None),
        (vec!["extract", xlf_s, "-o", out_xlf_s, "--json"], None),
        (
            vec!["reconstruct", out_xlf_s, "-o", recon_xlf_s, "--json"],
            None,
        ),
        (vec!["roundtrip", xlf_s, "-o", rt_xlf_s, "--json"], None),
        (
            vec!["segment", "--locale", "en", "--stdin", "--json"],
            Some("Dr. Smith went home. He rested."),
        ),
        (vec!["srx-export", "-o", srx_s, "--json"], None),
        (
            vec!["icu-parse", "--stdin", "--json"],
            Some("{count, plural, one {# item} other {# items}}"),
        ),
        (
            vec![
                "icu-plural",
                "--locale",
                "en",
                "--kind",
                "cardinal",
                "--stdin",
                "--json",
            ],
            Some(r#"["0", "1", "2"]"#),
        ),
        (vec!["ftl-parse", ftl_s, "--json"], None),
        // Single-file lqa without --sarif and without --batch is Free
        (vec!["lqa", xlf_s, "--json"], None),
        (vec!["licence", "status", "--json"], None),
    ] {
        let out = run_cli(&home, None, &args, stdin);
        assert_eq!(
            out.status.code(),
            Some(0),
            "free command {:?} failed: stderr={}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unlicensed_pro_commands_exit_3_with_helpful_message() {
    let dir = temp_workspace("gated_unlicensed");
    let home = dir.join("home");
    fs::create_dir_all(&home).unwrap();

    let xlf = dir.join("sample.xlf");
    let xlf2 = dir.join("sample_v2.xlf");
    let tmx = dir.join("sample.tmx");
    let db = dir.join("tm.sqlite");
    let out_tmx = dir.join("exported.tmx");
    let sarif = dir.join("out.sarif");
    let lqa_batch = dir.join("lqa.jsonl");
    let sdl = dir.join("sample.sdlxliff");
    let mig_out = dir.join("migrated.xlf");
    let src_txt = dir.join("src.txt");
    let trg_txt = dir.join("trg.txt");
    let review_out = dir.join("review.html");
    let manifest = dir.join("bifolio.toml");
    let pipe_in = dir.join("pipe_in");
    let pipe_out = dir.join("pipe_out");

    fs::create_dir_all(&pipe_in).unwrap();
    fs::write(&xlf, SAMPLE_XLF).unwrap();
    fs::write(&xlf2, SAMPLE_XLF_V2).unwrap();
    fs::write(&tmx, SAMPLE_TMX).unwrap();
    fs::write(&sdl, SAMPLE_SDLXLIFF).unwrap();
    fs::write(&src_txt, "Save changes.\n").unwrap();
    fs::write(&trg_txt, "Änderungen speichern.\n").unwrap();
    fs::write(
        &lqa_batch,
        r#"{"id":"c1","source_locale":"en","target_locale":"de","source":"Save","target":"Speichern"}"#,
    )
    .unwrap();
    fs::write(
        &manifest,
        "[project]\nname = \"demo\"\nsource_locale = \"en\"\ntarget_locales = [\"de\"]\n",
    )
    .unwrap();
    fs::write(pipe_in.join("app.xlf"), SAMPLE_XLF).unwrap();

    let cases: Vec<(Vec<&str>, bool)> = vec![
        (
            vec![
                "tm-import",
                tmx.to_str().unwrap(),
                "--db",
                db.to_str().unwrap(),
            ],
            false,
        ),
        (
            vec![
                "tm-import",
                tmx.to_str().unwrap(),
                "--db",
                db.to_str().unwrap(),
                "--json",
            ],
            true,
        ),
        (
            vec![
                "tm-export",
                "--db",
                db.to_str().unwrap(),
                "-o",
                out_tmx.to_str().unwrap(),
                "--json",
            ],
            true,
        ),
        (
            vec![
                "tm-query",
                "--db",
                db.to_str().unwrap(),
                "--source",
                "en",
                "--target",
                "de",
                "--text",
                "Save changes",
                "--json",
            ],
            true,
        ),
        (
            vec![
                "tm-analyze",
                xlf.to_str().unwrap(),
                "--db",
                db.to_str().unwrap(),
                "--json",
            ],
            true,
        ),
        (
            vec![
                "lqa",
                xlf.to_str().unwrap(),
                "--sarif",
                sarif.to_str().unwrap(),
            ],
            false,
        ),
        (
            vec![
                "lqa",
                xlf.to_str().unwrap(),
                "--sarif",
                sarif.to_str().unwrap(),
                "--json",
            ],
            true,
        ),
        (
            vec!["lqa", "--batch", lqa_batch.to_str().unwrap(), "--json"],
            true,
        ),
        (
            vec![
                "migrate",
                sdl.to_str().unwrap(),
                "--from",
                "sdlxliff",
                "-o",
                mig_out.to_str().unwrap(),
                "--json",
            ],
            true,
        ),
        (
            vec!["diff", xlf.to_str().unwrap(), xlf2.to_str().unwrap()],
            false,
        ),
        (
            vec![
                "align",
                src_txt.to_str().unwrap(),
                trg_txt.to_str().unwrap(),
                "--source",
                "en",
                "--target",
                "de",
                "--json",
            ],
            true,
        ),
        (
            vec![
                "review-pack",
                xlf.to_str().unwrap(),
                "-o",
                review_out.to_str().unwrap(),
                "--json",
            ],
            true,
        ),
        (
            vec!["sync-plan", manifest.to_str().unwrap(), "--json"],
            true,
        ),
        (
            vec![
                "pipeline",
                pipe_in.to_str().unwrap(),
                "--tm",
                tmx.to_str().unwrap(),
                "--out",
                pipe_out.to_str().unwrap(),
                "--json",
            ],
            true,
        ),
    ];

    for (args, expect_json) in cases {
        let out = run_cli(&home, None, &args, None);
        assert_gated_exit_3(&out, expect_json);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn valid_pro_key_unlocks_all_gated_commands_and_respects_precedence() {
    let dir = temp_workspace("pro_unlock");
    let home = dir.join("home");
    fs::create_dir_all(home.join(".config").join("bifolio")).unwrap();

    let pro_key = mint_dev_token(LicenceTier::Pro, -1, 30);
    let free_key = mint_dev_token(LicenceTier::Free, -1, 30);
    let grace_key = mint_dev_token(LicenceTier::Pro, -400, -3); // within 14-day grace
    let expired_key = mint_dev_token(LicenceTier::Pro, -400, -30); // past 14-day grace

    let xlf = dir.join("sample.xlf");
    let xlf2 = dir.join("sample_v2.xlf");
    let tmx = dir.join("sample.tmx");
    let db = dir.join("tm.sqlite");
    let out_tmx = dir.join("exported.tmx");
    let sarif = dir.join("out.sarif");
    let lqa_batch = dir.join("lqa.jsonl");
    let sdl = dir.join("sample.sdlxliff");
    let mig_out = dir.join("migrated.xlf");
    let src_txt = dir.join("src.txt");
    let trg_txt = dir.join("trg.txt");
    let review_out = dir.join("review.html");
    let manifest = dir.join("bifolio.toml");
    let pipe_in = dir.join("pipe_in");
    let pipe_out = dir.join("pipe_out");
    let explicit_key_file = dir.join("my_pro.key");

    fs::create_dir_all(&pipe_in).unwrap();
    fs::write(&xlf, SAMPLE_XLF).unwrap();
    fs::write(&xlf2, SAMPLE_XLF_V2).unwrap();
    fs::write(&tmx, SAMPLE_TMX).unwrap();
    fs::write(&sdl, SAMPLE_SDLXLIFF).unwrap();
    fs::write(&src_txt, "Save changes.\n").unwrap();
    fs::write(&trg_txt, "Änderungen speichern.\n").unwrap();
    fs::write(
        &lqa_batch,
        r#"{"id":"c1","source_locale":"en","target_locale":"de","source":"Save","target":"Speichern"}"#,
    )
    .unwrap();
    fs::write(
        &manifest,
        "[project]\nname = \"demo\"\nsource_locale = \"en\"\ntarget_locales = [\"de\"]\n",
    )
    .unwrap();
    fs::write(pipe_in.join("app.xlf"), SAMPLE_XLF).unwrap();
    fs::write(&explicit_key_file, format!("{pro_key}\n")).unwrap();

    // 1. Free-tier signed key and expired-past-grace key are still rejected with exit 3
    let out_free = run_cli(
        &home,
        Some(&free_key),
        &[
            "tm-import",
            tmx.to_str().unwrap(),
            "--db",
            db.to_str().unwrap(),
        ],
        None,
    );
    assert_gated_exit_3(&out_free, false);

    let out_expired = run_cli(
        &home,
        Some(&expired_key),
        &[
            "tm-import",
            tmx.to_str().unwrap(),
            "--db",
            db.to_str().unwrap(),
        ],
        None,
    );
    assert_gated_exit_3(&out_expired, false);

    // 2. Expired key within 14-day grace period still unlocks Pro commands
    let out_grace = run_cli(
        &home,
        Some(&grace_key),
        &[
            "lqa",
            xlf.to_str().unwrap(),
            "--sarif",
            sarif.to_str().unwrap(),
            "--json",
        ],
        None,
    );
    assert_eq!(out_grace.status.code(), Some(0));

    // 3. Key loaded via BIFOLIO_LICENCE_KEY unlocks every gated command
    for args in [
        vec![
            "tm-import",
            tmx.to_str().unwrap(),
            "--db",
            db.to_str().unwrap(),
            "--json",
        ],
        vec![
            "tm-export",
            "--db",
            db.to_str().unwrap(),
            "-o",
            out_tmx.to_str().unwrap(),
            "--json",
        ],
        vec![
            "tm-query",
            "--db",
            db.to_str().unwrap(),
            "--source",
            "en",
            "--target",
            "de",
            "--text",
            "Save changes",
            "--json",
        ],
        vec![
            "tm-analyze",
            xlf.to_str().unwrap(),
            "--db",
            db.to_str().unwrap(),
            "--json",
        ],
        vec![
            "lqa",
            xlf.to_str().unwrap(),
            "--sarif",
            sarif.to_str().unwrap(),
            "--json",
        ],
        vec!["lqa", "--batch", lqa_batch.to_str().unwrap(), "--json"],
        vec![
            "migrate",
            sdl.to_str().unwrap(),
            "--from",
            "sdlxliff",
            "-o",
            mig_out.to_str().unwrap(),
            "--json",
        ],
        vec![
            "diff",
            xlf.to_str().unwrap(),
            xlf2.to_str().unwrap(),
            "--json",
        ],
        vec![
            "align",
            src_txt.to_str().unwrap(),
            trg_txt.to_str().unwrap(),
            "--source",
            "en",
            "--target",
            "de",
            "--json",
        ],
        vec![
            "review-pack",
            xlf.to_str().unwrap(),
            "-o",
            review_out.to_str().unwrap(),
            "--json",
        ],
        vec!["sync-plan", manifest.to_str().unwrap(), "--json"],
        vec![
            "pipeline",
            pipe_in.to_str().unwrap(),
            "--tm",
            tmx.to_str().unwrap(),
            "--out",
            pipe_out.to_str().unwrap(),
            "--json",
        ],
    ] {
        let out = run_cli(&home, Some(&pro_key), &args, None);
        assert_eq!(
            out.status.code(),
            Some(0),
            "licensed command {:?} failed: stderr={}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // 4. Key loaded from ~/.config/bifolio/licence.key
    let cfg_key_path = home.join(".config").join("bifolio").join("licence.key");
    fs::write(&cfg_key_path, format!("{pro_key}\n")).unwrap();
    let out_cfg = run_cli(
        &home,
        None,
        &[
            "diff",
            xlf.to_str().unwrap(),
            xlf2.to_str().unwrap(),
            "--json",
        ],
        None,
    );
    assert_eq!(out_cfg.status.code(), Some(0));

    // Also verify `licence status` picks up ~/.config/bifolio/licence.key
    let out_status = run_cli(&home, None, &["licence", "status", "--json"], None);
    assert_eq!(out_status.status.code(), Some(0));
    let status_val: serde_json::Value = serde_json::from_slice(&out_status.stdout).unwrap();
    assert_eq!(status_val["status"], "valid");

    // 5. Precedence: invalid key in ~/.config/bifolio/licence.key overridden by valid BIFOLIO_LICENCE_KEY
    fs::write(&cfg_key_path, "INVALID-CFG-KEY\n").unwrap();
    let out_env_wins = run_cli(
        &home,
        Some(&pro_key),
        &[
            "diff",
            xlf.to_str().unwrap(),
            xlf2.to_str().unwrap(),
            "--json",
        ],
        None,
    );
    assert_eq!(out_env_wins.status.code(), Some(0));

    // 6. Precedence: invalid env key overridden by --licence <file> (and --licence <token>)
    let out_flag_file_wins = run_cli(
        &home,
        Some("INVALID-ENV-KEY"),
        &[
            "--licence",
            explicit_key_file.to_str().unwrap(),
            "diff",
            xlf.to_str().unwrap(),
            xlf2.to_str().unwrap(),
            "--json",
        ],
        None,
    );
    assert_eq!(out_flag_file_wins.status.code(), Some(0));

    // Also works when --licence is passed AFTER the subcommand
    let out_flag_after = run_cli(
        &home,
        Some("INVALID-ENV-KEY"),
        &[
            "diff",
            xlf.to_str().unwrap(),
            xlf2.to_str().unwrap(),
            "--licence",
            &pro_key,
            "--json",
        ],
        None,
    );
    assert_eq!(out_flag_after.status.code(), Some(0));

    // 7. Precedence: invalid --licence overrides valid env key -> exit 3
    let out_bad_flag = run_cli(
        &home,
        Some(&pro_key),
        &[
            "--licence",
            "NOT-A-VALID-KEY",
            "diff",
            xlf.to_str().unwrap(),
            xlf2.to_str().unwrap(),
        ],
        None,
    );
    assert_gated_exit_3(&out_bad_flag, false);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn auto_format_reads_the_xliff_version_from_the_file() {
    let home = temp_workspace("xliff_auto");
    let xliff12 = SAMPLE_SDLXLIFF;
    for (name, content, expected) in [
        ("old.xlf", xliff12, "format=Xliff12"),
        ("old.xliff", xliff12, "format=Xliff12"),
        ("new.xlf", SAMPLE_XLF, "format=Xliff20"),
    ] {
        let path = home.join(name);
        fs::write(&path, content).expect("write sample");
        let file = path.to_str().expect("path");
        let out = run_cli(&home, None, &["inspect", file, "--format", "auto"], None);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && stdout.contains(expected) && stdout.contains("segments=1"),
            "{name}: {stdout}{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let _ = fs::remove_dir_all(home);
}
