/**
 * Web Crypto primitives shared identically by Cloudflare Workers (workerd) and Node 22+.
 * - Ed25519 PKCS#8 seed import, deterministic licence signing, and signature verification.
 * - Stripe-Signature HMAC-SHA256 verification with constant-time comparison and replay tolerance.
 */

export const TOKEN_PREFIX = "BFL1";

/** RFC 8410 PKCS#8 DER prefix for a raw 32-byte Ed25519 private seed. */
const ED25519_PKCS8_PREFIX = new Uint8Array([
  0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06,
  0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
]);

/** RFC 8410 SPKI DER prefix for a raw 32-byte Ed25519 public key. */
const ED25519_SPKI_PREFIX = new Uint8Array([
  0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65,
  0x70, 0x03, 0x21, 0x00,
]);

const textEncoder = new TextEncoder();

export interface LicenceClaims {
  licence_id: string;
  tier: "free" | "pro" | "team" | "site";
  holder_email: string;
  holder_org?: string;
  seats: number;
  issued_at: string;
  expires_at: string;
  features: string[];
  key_id: string;
}

export function hexToBytes(hex: string): Uint8Array {
  const clean = hex.trim();
  if (clean.length % 2 !== 0 || !/^[0-9a-fA-F]*$/.test(clean)) {
    throw new Error("invalid hex string");
  }
  const out = new Uint8Array(clean.length / 2);
  for (let i = 0; i < out.length; i++) {
    out[i] = parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

export function bytesToHex(bytes: Uint8Array): string {
  let out = "";
  for (let i = 0; i < bytes.length; i++) {
    out += bytes[i].toString(16).padStart(2, "0");
  }
  return out;
}

export function base64UrlEncode(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

export function base64UrlDecode(input: string): Uint8Array {
  const padded = input.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((input.length + 3) % 4);
  const binary = atob(padded);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

export function timingSafeEqual(a: Uint8Array, b: Uint8Array): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) {
    diff |= a[i] ^ b[i];
  }
  return diff === 0;
}

/** Sign `claims` using Web Crypto Ed25519 into `BFL1.<payload_b64url>.<sig_b64url>`. */
export async function signLicenceToken(
  claims: LicenceClaims,
  privateSeedHex: string,
  prefix: string = TOKEN_PREFIX,
): Promise<string> {
  const seed = hexToBytes(privateSeedHex);
  if (seed.length !== 32) {
    throw new Error(`Ed25519 private seed must be 32 bytes (64 hex chars), got ${seed.length}`);
  }
  const pkcs8 = new Uint8Array(ED25519_PKCS8_PREFIX.length + seed.length);
  pkcs8.set(ED25519_PKCS8_PREFIX, 0);
  pkcs8.set(seed, ED25519_PKCS8_PREFIX.length);

  const privateKey = await crypto.subtle.importKey(
    "pkcs8",
    pkcs8,
    { name: "Ed25519" },
    false,
    ["sign"],
  );

  const payloadJson = JSON.stringify(claims);
  const payloadB64 = base64UrlEncode(textEncoder.encode(payloadJson));
  const sigBuf = await crypto.subtle.sign("Ed25519", privateKey, textEncoder.encode(payloadB64));
  const sigB64 = base64UrlEncode(new Uint8Array(sigBuf));
  return `${prefix}.${payloadB64}.${sigB64}`;
}

/** Verify a `BFL1.<payload>.<sig>` token using a 32-byte hex Ed25519 public key. */
export async function verifyLicenceToken(
  token: string,
  publicKeyHex: string,
): Promise<{ valid: boolean; claims?: LicenceClaims; error?: string }> {
  const parts = token.trim().split(".");
  if (parts.length !== 3 || (parts[0] !== "BFL1" && parts[0] !== "BIFOLIO-v1")) {
    return { valid: false, error: "malformed token format" };
  }
  const pubBytes = hexToBytes(publicKeyHex);
  if (pubBytes.length !== 32) {
    return { valid: false, error: "invalid public key length" };
  }
  const spki = new Uint8Array(ED25519_SPKI_PREFIX.length + pubBytes.length);
  spki.set(ED25519_SPKI_PREFIX, 0);
  spki.set(pubBytes, ED25519_SPKI_PREFIX.length);

  const pubKey = await crypto.subtle.importKey(
    "spki",
    spki,
    { name: "Ed25519" },
    false,
    ["verify"],
  );

  let sigBytes: Uint8Array;
  try {
    sigBytes = base64UrlDecode(parts[2]);
  } catch {
    return { valid: false, error: "invalid base64url signature" };
  }

  const ok = await crypto.subtle.verify(
    "Ed25519",
    pubKey,
    sigBytes,
    textEncoder.encode(parts[1]),
  );
  if (!ok) {
    return { valid: false, error: "Ed25519 signature mismatch" };
  }
  const decoded = new TextDecoder().decode(base64UrlDecode(parts[1]));
  return { valid: true, claims: JSON.parse(decoded) as LicenceClaims };
}

/** Compute a Stripe `Stripe-Signature` header value (used by tests). */
export async function computeStripeSignatureHeader(
  rawBody: string,
  webhookSecret: string,
  timestampSec: number = Math.floor(Date.now() / 1000),
): Promise<string> {
  const key = await crypto.subtle.importKey(
    "raw",
    textEncoder.encode(webhookSecret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const signedPayload = `${timestampSec}.${rawBody}`;
  const mac = new Uint8Array(
    await crypto.subtle.sign("HMAC", key, textEncoder.encode(signedPayload)),
  );
  return `t=${timestampSec},v1=${bytesToHex(mac)}`;
}

/**
 * Verify Stripe's `Stripe-Signature` header using HMAC-SHA256 + constant-time equality
 * + replay timestamp window (default 300s).
 */
export async function verifyStripeSignature(
  rawBody: string,
  signatureHeader: string | null,
  webhookSecret: string,
  toleranceSec: number = 300,
  nowSec: number = Math.floor(Date.now() / 1000),
): Promise<{ ok: boolean; error?: string; timestamp?: number }> {
  if (!signatureHeader || !signatureHeader.trim()) {
    return { ok: false, error: "missing Stripe-Signature header" };
  }
  if (!webhookSecret || !webhookSecret.trim()) {
    return { ok: false, error: "webhook signing secret is not configured" };
  }

  let timestampStr: string | null = null;
  const v1Sigs: string[] = [];
  for (const part of signatureHeader.split(",")) {
    const idx = part.indexOf("=");
    if (idx <= 0) continue;
    const k = part.slice(0, idx).trim();
    const v = part.slice(idx + 1).trim();
    if (k === "t") timestampStr = v;
    else if (k === "v1") v1Sigs.push(v);
  }

  if (!timestampStr || v1Sigs.length === 0) {
    return { ok: false, error: "Stripe-Signature missing t or v1 component" };
  }
  const timestamp = Number(timestampStr);
  if (!Number.isFinite(timestamp) || timestamp <= 0) {
    return { ok: false, error: "invalid timestamp in Stripe-Signature" };
  }
  if (toleranceSec > 0 && Math.abs(nowSec - timestamp) > toleranceSec) {
    return { ok: false, error: `Stripe-Signature timestamp outside ${toleranceSec}s tolerance` };
  }

  const key = await crypto.subtle.importKey(
    "raw",
    textEncoder.encode(webhookSecret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const expected = new Uint8Array(
    await crypto.subtle.sign("HMAC", key, textEncoder.encode(`${timestampStr}.${rawBody}`)),
  );

  for (const candidateHex of v1Sigs) {
    try {
      const candidate = hexToBytes(candidateHex);
      if (timingSafeEqual(expected, candidate)) {
        return { ok: true, timestamp };
      }
    } catch {
      // Ignore malformed hex candidate and continue checking any remaining v1 values.
    }
  }
  return { ok: false, error: "Stripe-Signature HMAC-SHA256 mismatch" };
}
