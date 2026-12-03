//! Unicode CLDR 49 cardinal & ordinal plural rule engine (LDML TR35 exact decimal operands).

mod data;

use bifolio_core::{BifolioError, LocaleId, PluralCategory, Result};

/// LDML plural rule operand symbol (`n`, `i`, `v`, `w`, `f`, `t`, `c`, `e`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operand {
    /// Absolute value of the source number (exact integer + fraction).
    N,
    /// Integer digits of `n`.
    I,
    /// Number of visible fraction digits in `n`, with trailing zeros.
    V,
    /// Number of visible fraction digits in `n`, without trailing zeros.
    W,
    /// Visible fraction digits in `n`, with trailing zeros, as an integer.
    F,
    /// Visible fraction digits in `n`, without trailing zeros, as an integer.
    T,
    /// Compact decimal exponent value (`c`).
    C,
    /// Deprecated synonym for `c` (`e`).
    E,
}

/// Single LDML relation (`operand [% mod] (=|!=) range_list`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Relation {
    pub operand: Operand,
    pub modulo: Option<u64>,
    pub negated: bool,
    pub ranges: &'static [(u64, u64)],
}

/// Single category rule in disjunctive normal form (`OR` of `AND` clauses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rule {
    pub category: PluralCategory,
    pub any_of: &'static [&'static [Relation]],
}

/// Exact LDML TR35 plural operands computed strictly from decimal / compact strings
/// (never via lossy floating-point arithmetic).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluralOperands {
    /// Integer digits of `|n|` (parsed as `u128`, exact for up to 38 digits).
    pub i: u128,
    /// Exact canonical integer digit string when `|n|` exceeds `u128`, or empty when `i` is exact.
    large_int_digits: Option<String>,
    /// Number of visible fraction digits, including trailing zeros.
    pub v: u64,
    /// Number of visible fraction digits, excluding trailing zeros.
    pub w: u64,
    /// Visible fraction digits with trailing zeros as an integer.
    pub f: u128,
    /// Visible fraction digits without trailing zeros as an integer.
    pub t: u128,
    /// Compact decimal exponent value (`c` / `e`).
    pub c: u64,
}

impl PluralOperands {
    /// Parse exact LDML operands from a decimal, scientific (`1e6`), or compact (`1.2c6`) string.
    pub fn parse(raw: &str) -> Result<Self> {
        let s = raw.trim();
        if s.is_empty() {
            return Err(BifolioError::InvalidArgument(
                "empty plural numeric operand".to_string(),
            ));
        }

        // Strip optional leading sign (LDML operands use absolute value).
        let unsigned = s
            .strip_prefix('+')
            .or_else(|| s.strip_prefix('-'))
            .unwrap_or(s);

        if unsigned.is_empty() {
            return Err(BifolioError::InvalidArgument(format!(
                "invalid plural numeric operand '{raw}'"
            )));
        }

        // Split optional exponent (`c`/`C`/`e`/`E`).
        let (mantissa, exp_val, is_compact_exp) = if let Some(pos) =
            unsigned.find(['c', 'C', 'e', 'E'])
        {
            let mant = &unsigned[..pos];
            let exp_str = &unsigned[pos + 1..];
            if mant.is_empty() || exp_str.is_empty() {
                return Err(BifolioError::InvalidArgument(format!(
                    "invalid exponent in plural operand '{raw}'"
                )));
            }
            let exp: i32 = exp_str.parse().map_err(|_| {
                BifolioError::InvalidArgument(format!("invalid exponent in plural operand '{raw}'"))
            })?;
            (mant, exp, exp >= 0)
        } else {
            (unsigned, 0i32, false)
        };

        // Split mantissa into integer and fractional digit strings.
        let (raw_int, raw_frac) = match mantissa.split_once('.') {
            Some((a, b)) => (a, b),
            None => (mantissa, ""),
        };

        if (raw_int.is_empty() && raw_frac.is_empty())
            || !raw_int.bytes().all(|b| b.is_ascii_digit())
            || !raw_frac.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(BifolioError::InvalidArgument(format!(
                "invalid plural numeric operand '{raw}'"
            )));
        }

        // Bound exponents to prevent unbounded memory/CPU DoS and i32::MIN negation overflow.
        const MAX_ABS_EXPONENT: u32 = 1024;
        if exp_val.unsigned_abs() > MAX_ABS_EXPONENT {
            return Err(BifolioError::InvalidArgument(format!(
                "plural numeric exponent out of supported range in '{raw}'"
            )));
        }

        // Apply decimal point shift for exponent.
        let (int_str, frac_str, c) = if exp_val == 0 {
            (
                strip_leading_zeros(raw_int).to_string(),
                raw_frac.to_string(),
                0u64,
            )
        } else if exp_val > 0 {
            let shift = exp_val as usize;
            let mut int_buf = String::with_capacity(raw_int.len() + shift);
            int_buf.push_str(raw_int);
            let frac_out = if shift <= raw_frac.len() {
                int_buf.push_str(&raw_frac[..shift]);
                raw_frac[shift..].to_string()
            } else {
                int_buf.push_str(raw_frac);
                for _ in 0..(shift - raw_frac.len()) {
                    int_buf.push('0');
                }
                String::new()
            };
            let compact = if is_compact_exp { exp_val as u64 } else { 0 };
            (strip_leading_zeros(&int_buf).to_string(), frac_out, compact)
        } else {
            let shift = exp_val.unsigned_abs() as usize;
            let (int_out, frac_out) = if shift < raw_int.len() {
                let split_at = raw_int.len() - shift;
                let mut fbuf = String::with_capacity(shift + raw_frac.len());
                fbuf.push_str(&raw_int[split_at..]);
                fbuf.push_str(raw_frac);
                (strip_leading_zeros(&raw_int[..split_at]).to_string(), fbuf)
            } else {
                let mut fbuf = String::with_capacity(shift + raw_frac.len());
                for _ in 0..(shift - raw_int.len()) {
                    fbuf.push('0');
                }
                fbuf.push_str(raw_int);
                fbuf.push_str(raw_frac);
                ("0".to_string(), fbuf)
            };
            (int_out, frac_out, 0u64)
        };

        let (i, large_int_digits) = match int_str.parse::<u128>() {
            Ok(val) => (val, None),
            Err(_) => (u128::MAX, Some(int_str)),
        };

        let v = frac_str.len() as u64;
        let trimmed_frac = frac_str.trim_end_matches('0');
        let w = trimmed_frac.len() as u64;
        let f = if frac_str.is_empty() {
            0
        } else {
            parse_digits_saturating(&frac_str)
        };
        let t = if trimmed_frac.is_empty() {
            0
        } else {
            parse_digits_saturating(trimmed_frac)
        };

        Ok(Self {
            i,
            large_int_digits,
            v,
            w,
            f,
            t,
            c,
        })
    }

    /// Construct operands from an `f64` value (using Rust's exact shortest representation).
    pub fn from_f64(value: f64) -> Result<Self> {
        if !value.is_finite() {
            return Err(BifolioError::InvalidArgument(format!(
                "non-finite numeric operand '{value}'"
            )));
        }
        let abs = if value == 0.0 { 0.0 } else { value.abs() };
        Self::parse(&format!("{abs}"))
    }

    /// Deprecated alias for `c` (compact decimal exponent).
    #[inline]
    pub fn e(&self) -> u64 {
        self.c
    }

    /// True if the exact numeric value has no non-zero fractional digits (`t == 0` / `w == 0`).
    #[inline]
    pub fn has_zero_fraction(&self) -> bool {
        self.w == 0
    }

    /// Exact `i % m`, even for integers exceeding `u128`.
    #[inline]
    fn i_mod(&self, m: u64) -> u64 {
        if let Some(ref digits) = self.large_int_digits {
            let mut rem = 0u64;
            for b in digits.bytes() {
                rem = (rem * 10 + u64::from(b - b'0')) % m;
            }
            rem
        } else {
            (self.i % u128::from(m)) as u64
        }
    }

    /// Evaluate a single LDML relation (`operand [% mod] (=|!=) ranges`).
    fn matches_relation(&self, rel: &Relation) -> bool {
        let eq = match rel.operand {
            Operand::N => {
                // In LDML TR35, `n` (or `n % m`) equals an integer or integer range a..b
                // if and only if `n` has no non-zero fractional part (`w == 0`) AND
                // `i` (or `i % m`) falls inside one of the inclusive integer ranges.
                if !self.has_zero_fraction() {
                    false
                } else {
                    self.matches_int_operand(self.i, self.large_int_digits.as_deref(), rel)
                }
            }
            Operand::I => self.matches_int_operand(self.i, self.large_int_digits.as_deref(), rel),
            Operand::V => matches_u128(u128::from(self.v), rel.modulo, rel.ranges),
            Operand::W => matches_u128(u128::from(self.w), rel.modulo, rel.ranges),
            Operand::F => matches_u128(self.f, rel.modulo, rel.ranges),
            Operand::T => matches_u128(self.t, rel.modulo, rel.ranges),
            Operand::C | Operand::E => matches_u128(u128::from(self.c), rel.modulo, rel.ranges),
        };
        if rel.negated { !eq } else { eq }
    }

    #[inline]
    fn matches_int_operand(&self, val: u128, large: Option<&str>, rel: &Relation) -> bool {
        if let Some(m) = rel.modulo {
            let r = if large.is_some() {
                self.i_mod(m)
            } else {
                (val % u128::from(m)) as u64
            };
            rel.ranges.iter().any(|&(lo, hi)| r >= lo && r <= hi)
        } else if large.is_some() {
            // Any integer > u128::MAX is strictly larger than all u64 CLDR bounds.
            false
        } else {
            rel.ranges
                .iter()
                .any(|&(lo, hi)| val >= u128::from(lo) && val <= u128::from(hi))
        }
    }
}

#[inline]
fn matches_u128(val: u128, modulo: Option<u64>, ranges: &[(u64, u64)]) -> bool {
    let target = match modulo {
        Some(m) => val % u128::from(m),
        None => val,
    };
    ranges
        .iter()
        .any(|&(lo, hi)| target >= u128::from(lo) && target <= u128::from(hi))
}

fn strip_leading_zeros(s: &str) -> &str {
    let trimmed = s.trim_start_matches('0');
    if trimmed.is_empty() { "0" } else { trimmed }
}

fn parse_digits_saturating(s: &str) -> u128 {
    let trimmed = strip_leading_zeros(s);
    trimmed.parse::<u128>().unwrap_or(u128::MAX)
}

/// Evaluate a CLDR 49 cardinal or ordinal plural category from exact operands.
pub fn evaluate_plural(
    locale: &LocaleId,
    operands: &PluralOperands,
    ordinal: bool,
) -> PluralCategory {
    let table = if ordinal {
        data::ORDINAL_RULES
    } else {
        data::CARDINAL_RULES
    };

    let Some(rules) = lookup_rules(table, locale) else {
        return PluralCategory::Other;
    };

    for rule in rules {
        let matched = rule
            .any_of
            .iter()
            .any(|and_clause| and_clause.iter().all(|rel| operands.matches_relation(rel)));
        if matched {
            return rule.category;
        }
    }
    PluralCategory::Other
}

/// Return the ordered set of CLDR plural categories used by `locale` (always includes `Other`).
pub fn plural_categories_for_locale(locale: &LocaleId, ordinal: bool) -> Vec<PluralCategory> {
    let table = if ordinal {
        data::ORDINAL_RULES
    } else {
        data::CARDINAL_RULES
    };
    let mut cats = Vec::new();
    if let Some(rules) = lookup_rules(table, locale) {
        for rule in rules {
            if !cats.contains(&rule.category) {
                cats.push(rule.category);
            }
        }
    }
    cats.push(PluralCategory::Other);
    cats
}

/// Return all CLDR 49 locale keys covered for cardinal or ordinal rules.
pub fn supported_locales(ordinal: bool) -> Vec<&'static str> {
    let table = if ordinal {
        data::ORDINAL_RULES
    } else {
        data::CARDINAL_RULES
    };
    table.iter().map(|(loc, _)| *loc).collect()
}

fn lookup_rules(
    table: &[(&'static str, &'static [Rule])],
    locale: &LocaleId,
) -> Option<&'static [Rule]> {
    // 1. Check standard fallback chain (full canonical, lang-Script, lang).
    for candidate in locale.fallback_chain() {
        if let Ok(idx) = table.binary_search_by_key(&candidate.as_str(), |(k, _)| *k) {
            return Some(table[idx].1);
        }
    }
    // 2. Also check lang-REGION if a script was present (e.g. `pt-Latn-PT` -> `pt-PT`).
    if locale.script.is_some()
        && let Some(ref region) = locale.region
    {
        let lang_reg = format!("{}-{region}", locale.language);
        if let Ok(idx) = table.binary_search_by_key(&lang_reg.as_str(), |(k, _)| *k) {
            return Some(table[idx].1);
        }
    }
    None
}

/// Evaluate a dynamic LDML plural condition string (e.g. `"i = 1 and v = 0"`) against `operands`.
pub fn eval_ldml_condition(condition: &str, operands: &PluralOperands) -> Result<bool> {
    let trimmed = condition.split('@').next().unwrap_or("").trim();
    if trimmed.is_empty() {
        return Ok(true);
    }
    for or_part in trimmed.split(" or ") {
        let mut all_ok = true;
        for and_part in or_part.split(" and ") {
            if !eval_dynamic_relation(and_part.trim(), operands)? {
                all_ok = false;
                break;
            }
        }
        if all_ok {
            return Ok(true);
        }
    }
    Ok(false)
}

fn eval_dynamic_relation(rel_str: &str, operands: &PluralOperands) -> Result<bool> {
    let (lhs, rhs, negated) = if let Some((l, r)) = rel_str.split_once("!=") {
        (l.trim(), r.trim(), true)
    } else if let Some((l, r)) = rel_str.split_once('=') {
        (l.trim(), r.trim(), false)
    } else {
        return Err(BifolioError::Icu {
            message: format!("invalid LDML relation '{rel_str}'"),
            offset: None,
        });
    };

    let (op_str, modulo) = if let Some((o, m)) = lhs.split_once('%') {
        let m_val = m.trim().parse::<u64>().map_err(|_| BifolioError::Icu {
            message: format!("invalid LDML modulus '{m}'"),
            offset: None,
        })?;
        if m_val == 0 {
            return Err(BifolioError::Icu {
                message: "LDML modulus cannot be zero".to_string(),
                offset: None,
            });
        }
        (o.trim(), Some(m_val))
    } else {
        (lhs, None)
    };

    let operand = match op_str {
        "n" => Operand::N,
        "i" => Operand::I,
        "v" => Operand::V,
        "w" => Operand::W,
        "f" => Operand::F,
        "t" => Operand::T,
        "c" => Operand::C,
        "e" => Operand::E,
        other => {
            return Err(BifolioError::Icu {
                message: format!("unknown LDML operand '{other}'"),
                offset: None,
            });
        }
    };

    let mut ranges = Vec::new();
    for item in rhs.split(',') {
        let t = item.trim();
        if let Some((a, b)) = t.split_once("..") {
            let lo = a.trim().parse::<u64>().map_err(|_| BifolioError::Icu {
                message: format!("invalid LDML range start '{a}'"),
                offset: None,
            })?;
            let hi = b.trim().parse::<u64>().map_err(|_| BifolioError::Icu {
                message: format!("invalid LDML range end '{b}'"),
                offset: None,
            })?;
            ranges.push((lo, hi));
        } else {
            let v = t.parse::<u64>().map_err(|_| BifolioError::Icu {
                message: format!("invalid LDML integer '{t}'"),
                offset: None,
            })?;
            ranges.push((v, v));
        }
    }

    let eq = match operand {
        Operand::N => {
            if !operands.has_zero_fraction() {
                false
            } else {
                match_dyn_int(
                    operands.i,
                    operands.large_int_digits.as_deref(),
                    operands,
                    modulo,
                    &ranges,
                )
            }
        }
        Operand::I => match_dyn_int(
            operands.i,
            operands.large_int_digits.as_deref(),
            operands,
            modulo,
            &ranges,
        ),
        Operand::V => matches_u128(u128::from(operands.v), modulo, &ranges),
        Operand::W => matches_u128(u128::from(operands.w), modulo, &ranges),
        Operand::F => matches_u128(operands.f, modulo, &ranges),
        Operand::T => matches_u128(operands.t, modulo, &ranges),
        Operand::C | Operand::E => matches_u128(u128::from(operands.c), modulo, &ranges),
    };
    Ok(if negated { !eq } else { eq })
}

fn match_dyn_int(
    val: u128,
    large: Option<&str>,
    operands: &PluralOperands,
    modulo: Option<u64>,
    ranges: &[(u64, u64)],
) -> bool {
    if let Some(m) = modulo {
        let r = if large.is_some() {
            operands.i_mod(m)
        } else {
            (val % u128::from(m)) as u64
        };
        ranges.iter().any(|&(lo, hi)| r >= lo && r <= hi)
    } else if large.is_some() {
        false
    } else {
        ranges
            .iter()
            .any(|&(lo, hi)| val >= u128::from(lo) && val <= u128::from(hi))
    }
}
