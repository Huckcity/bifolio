use bifolio_core::{LicenceClaims, LicenceStatus, LicenceTier, LicenceVerifier};
use bifolio_licence::{
    ALT_TOKEN_PREFIX, DEV_KEY_ID, Ed25519LicenceVerifier, Feature, KeyRing, RevocationList,
    TOKEN_PREFIX, check_feature, default_features_for_tier, format_licence_id,
    inspect_claims_unverified, parse_signing_key_hex, parse_tier, sign_licence,
    sign_licence_with_prefix,
};
use ed25519_dalek::SigningKey;

fn make_claims(tier: LicenceTier) -> LicenceClaims {
    LicenceClaims {
        licence_id: format_licence_id(2026, 42),
        tier,
        holder_email: "buyer@localization.example".to_string(),
        holder_org: Some("Localization Co".to_string()),
        seats: tier.default_seats(),
        issued_at: "2026-03-01T12:00:00Z".to_string(),
        expires_at: "2027-03-01T12:00:00Z".to_string(),
        features: default_features_for_tier(tier),
        key_id: DEV_KEY_ID.to_string(),
    }
}

#[test]
fn deterministic_signing_and_unverified_inspection() {
    let sk = parse_signing_key_hex(&"00".repeat(32)).unwrap();
    let claims = make_claims(LicenceTier::Team);
    assert_eq!(claims.licence_id, "BFL-2026-000042");

    let tok1 = sign_licence(&claims, &sk).unwrap();
    let tok2 = sign_licence(&claims, &sk).unwrap();
    assert_eq!(
        tok1, tok2,
        "Ed25519 RFC 8032 signatures must be deterministic"
    );

    let inspected = inspect_claims_unverified(&tok1).unwrap();
    assert_eq!(inspected, claims);

    let alt = sign_licence_with_prefix(ALT_TOKEN_PREFIX, &claims, &sk).unwrap();
    assert!(alt.starts_with("BIFOLIO-v1."));
    assert_eq!(inspect_claims_unverified(&alt).unwrap(), claims);

    // Unsupported prefix rejected during signing
    assert!(sign_licence_with_prefix("BADPREFIX", &claims, &sk).is_err());

    // Whitespace around a valid token is trimmed during verification
    let verifier = Ed25519LicenceVerifier::default();
    let padded = format!("  {tok1}\n");
    assert_eq!(
        verifier.verify(&padded, "2026-06-01T00:00:00Z"),
        LicenceStatus::Valid(claims)
    );
}

#[test]
fn invalid_claim_structures_rejected_at_sign_time() {
    let sk = SigningKey::from_bytes(&[0u8; 32]);

    let mut zero_seats = make_claims(LicenceTier::Pro);
    zero_seats.seats = 0;
    assert!(sign_licence(&zero_seats, &sk).is_err());

    let mut inverted_dates = make_claims(LicenceTier::Pro);
    inverted_dates.expires_at = "2026-03-01T12:00:00Z".to_string();
    assert!(sign_licence(&inverted_dates, &sk).is_err());

    let mut empty_email = make_claims(LicenceTier::Pro);
    empty_email.holder_email = "   ".to_string();
    assert!(sign_licence(&empty_email, &sk).is_err());

    let mut empty_id = make_claims(LicenceTier::Pro);
    empty_id.licence_id.clear();
    assert!(sign_licence(&empty_id, &sk).is_err());
}

#[test]
fn revocation_list_json_formats_and_unrevoke() {
    let arr_json = r#"[
        {"licence_id":"BFL-2026-000042","reason":"subscription_cancelled","revoked_at":"2026-08-01T00:00:00Z"}
    ]"#;
    let mut list = RevocationList::from_json_str(arr_json).unwrap();
    assert_eq!(list.len(), 1);
    assert!(list.is_revoked("BFL-2026-000042"));

    let serialized = serde_json::to_string(&list).unwrap();
    let roundtripped = RevocationList::from_json_str(&serialized).unwrap();
    assert_eq!(list, roundtripped);

    assert!(list.unrevoke("BFL-2026-000042"));
    assert!(list.is_empty());
}

#[test]
fn parse_tier_and_keyring_with_pinned_key() {
    assert_eq!(parse_tier("free").unwrap(), LicenceTier::Free);
    assert_eq!(parse_tier("PRO").unwrap(), LicenceTier::Pro);
    assert_eq!(parse_tier("Team").unwrap(), LicenceTier::Team);
    assert_eq!(parse_tier("enterprise").unwrap(), LicenceTier::Site);
    assert!(parse_tier("gold").is_err());

    let custom_sk = SigningKey::from_bytes(&[0x77u8; 32]);
    let mut ring = KeyRing::new();
    ring.insert("k2026", custom_sk.verifying_key());
    let verifier = Ed25519LicenceVerifier::with_keyring(ring);

    let mut claims = make_claims(LicenceTier::Site);
    claims.key_id = "k2026".to_string();
    let tok = sign_licence_with_prefix(TOKEN_PREFIX, &claims, &custom_sk).unwrap();
    let status = verifier.verify(&tok, "2026-09-01T00:00:00Z");
    assert_eq!(status, LicenceStatus::Valid(claims));
    assert!(verifier.enforce_feature(&status, Feature::SdkApi).is_ok());
    assert!(check_feature(status.effective_tier(), Feature::SsoAudit).is_ok());
}
