//! Licence key discovery and loading across CLI flags, environment variables, and config files.

use std::fs;
use std::path::{Path, PathBuf};

use bifolio_core::Result;

use crate::{ALT_TOKEN_PREFIX, TOKEN_PREFIX};

/// Standard environment variable carrying a Bifolio offline Ed25519 licence token.
pub const ENV_LICENCE_KEY: &str = "BIFOLIO_LICENCE_KEY";

/// Human-readable default licence file path relative to the user's home directory.
pub const DEFAULT_LICENCE_DISPLAY_PATH: &str = "~/.config/bifolio/licence.key";

/// Origin from which a Bifolio licence token was loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenceSource {
    /// Raw token supplied directly via `--licence <key>` (or `--key <key>`).
    CliFlag,
    /// Token loaded from a file path passed to `--licence <file>`.
    CliFile(PathBuf),
    /// Token loaded from the `BIFOLIO_LICENCE_KEY` environment variable.
    EnvVar,
    /// Token loaded from the default user config file (`~/.config/bifolio/licence.key`).
    ConfigFile(PathBuf),
}

/// Loaded licence token paired with its resolved source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedLicence {
    /// Trimmed licence token string (still subject to Ed25519 signature verification).
    pub token: String,
    /// Where the token was loaded from.
    pub source: LicenceSource,
}

/// Return the default per-user licence file path (`~/.config/bifolio/licence.key`).
pub fn default_licence_file_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE")
            && !profile.is_empty()
        {
            return Some(
                PathBuf::from(profile)
                    .join(".config")
                    .join("bifolio")
                    .join("licence.key"),
            );
        }
        if let Some(appdata) = std::env::var_os("APPDATA")
            && !appdata.is_empty()
        {
            return Some(PathBuf::from(appdata).join("bifolio").join("licence.key"));
        }
        None
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var_os("HOME")?;
        if home.is_empty() {
            return None;
        }
        Some(
            PathBuf::from(home)
                .join(".config")
                .join("bifolio")
                .join("licence.key"),
        )
    }
}

fn looks_like_token(value: &str) -> bool {
    value
        .strip_prefix(TOKEN_PREFIX)
        .is_some_and(|rest| rest.starts_with('.'))
        || value
            .strip_prefix(ALT_TOKEN_PREFIX)
            .is_some_and(|rest| rest.starts_with('.'))
}

/// Resolve a `<key-or-file>` value: if it looks like a `BFL1.` / `BIFOLIO-v1.` token, return it
/// directly; otherwise if it points to an existing regular file, read and trim its contents;
/// otherwise treat it as a literal token string so the verifier produces a clear `Malformed` status.
pub fn resolve_key_or_file(raw: &str) -> Result<(String, Option<PathBuf>)> {
    let trimmed = raw.trim();
    if looks_like_token(trimmed) {
        return Ok((trimmed.to_string(), None));
    }
    let path = Path::new(trimmed);
    if path.is_file() {
        let contents = fs::read_to_string(path)?;
        return Ok((contents.trim().to_string(), Some(path.to_path_buf())));
    }
    Ok((trimmed.to_string(), None))
}

/// Load a licence token using deterministic precedence:
/// 1. `explicit` (`--licence <key-or-file>`)
/// 2. `env_val` (`BIFOLIO_LICENCE_KEY`)
/// 3. `default_file` (`~/.config/bifolio/licence.key`)
pub fn load_licence_key_from(
    explicit: Option<&str>,
    env_val: Option<&str>,
    default_file: Option<&Path>,
) -> Result<Option<LoadedLicence>> {
    if let Some(raw) = explicit {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let (token, file_path) = resolve_key_or_file(trimmed)?;
            let source = match file_path {
                Some(p) => LicenceSource::CliFile(p),
                None => LicenceSource::CliFlag,
            };
            return Ok(Some(LoadedLicence { token, source }));
        }
    }

    if let Some(raw) = env_val {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Ok(Some(LoadedLicence {
                token: trimmed.to_string(),
                source: LicenceSource::EnvVar,
            }));
        }
    }

    if let Some(path) = default_file
        && path.is_file()
    {
        let contents = fs::read_to_string(path)?;
        let trimmed = contents.trim();
        if !trimmed.is_empty() {
            return Ok(Some(LoadedLicence {
                token: trimmed.to_string(),
                source: LicenceSource::ConfigFile(path.to_path_buf()),
            }));
        }
    }

    Ok(None)
}

/// Load a licence token from the active environment in strict precedence order:
/// `--licence <key-or-file>` -> `BIFOLIO_LICENCE_KEY` -> `~/.config/bifolio/licence.key`.
pub fn load_licence_key(explicit: Option<&str>) -> Result<Option<LoadedLicence>> {
    let env_val = std::env::var(ENV_LICENCE_KEY).ok();
    let default_path = default_licence_file_path();
    load_licence_key_from(explicit, env_val.as_deref(), default_path.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bifolio_licence_loader_{label}_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn precedence_flag_beats_env_beats_config_file() {
        let dir = temp_dir("prec");
        let cfg_file = dir.join("licence.key");
        let flag_file = dir.join("explicit.key");
        fs::write(&cfg_file, "BFL1.from_cfg.sig\n").unwrap();
        fs::write(&flag_file, "  BFL1.from_flag_file.sig  \n").unwrap();

        // Config file used when flag and env absent
        let loaded = load_licence_key_from(None, None, Some(&cfg_file))
            .unwrap()
            .expect("from cfg");
        assert_eq!(loaded.token, "BFL1.from_cfg.sig");
        assert_eq!(loaded.source, LicenceSource::ConfigFile(cfg_file.clone()));

        // Env beats config file
        let loaded = load_licence_key_from(None, Some("BFL1.from_env.sig"), Some(&cfg_file))
            .unwrap()
            .expect("from env");
        assert_eq!(loaded.token, "BFL1.from_env.sig");
        assert_eq!(loaded.source, LicenceSource::EnvVar);

        // Explicit flag raw token beats env and config
        let loaded = load_licence_key_from(
            Some("BFL1.from_flag.sig"),
            Some("BFL1.from_env.sig"),
            Some(&cfg_file),
        )
        .unwrap()
        .expect("from flag");
        assert_eq!(loaded.token, "BFL1.from_flag.sig");
        assert_eq!(loaded.source, LicenceSource::CliFlag);

        // Explicit flag file path beats env and config
        let flag_path_str = flag_file.to_string_lossy().to_string();
        let loaded = load_licence_key_from(
            Some(&flag_path_str),
            Some("BFL1.from_env.sig"),
            Some(&cfg_file),
        )
        .unwrap()
        .expect("from flag file");
        assert_eq!(loaded.token, "BFL1.from_flag_file.sig");
        assert_eq!(loaded.source, LicenceSource::CliFile(flag_file.clone()));

        // Missing everywhere -> None
        let missing_cfg = dir.join("does_not_exist.key");
        assert!(
            load_licence_key_from(None, None, Some(&missing_cfg))
                .unwrap()
                .is_none()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn non_file_malformed_flag_passed_through_as_literal() {
        let loaded = load_licence_key_from(Some("NOT-A-KEY"), None, None)
            .unwrap()
            .expect("literal token");
        assert_eq!(loaded.token, "NOT-A-KEY");
        assert_eq!(loaded.source, LicenceSource::CliFlag);
    }
}
