export type PaidPlanId = "pro" | "team" | "site";

export interface CheckoutResult {
  ok: boolean;
  url?: string;
  message: string;
}

export interface ResendResult {
  ok: boolean;
  message: string;
}

export interface RetrievedLicence {
  ok: boolean;
  licenceKey?: string;
  tier?: string;
  seats?: number;
  email?: string;
  expiresAt?: string;
  message?: string;
}

export function getWorkerBaseUrl(): string {
  const raw = (import.meta.env.VITE_WORKER_URL as string | undefined) || "";
  return raw.trim().replace(/\/+$/, "");
}

export async function startCheckout(plan: PaidPlanId, email?: string): Promise<CheckoutResult> {
  const base = getWorkerBaseUrl();
  if (!base) {
    return {
      ok: false,
      message:
        "Checkout server URL is not configured in this local build. Set VITE_WORKER_URL to your Bifolio billing worker to open Stripe Checkout.",
    };
  }

  try {
    const res = await fetch(`${base}/api/checkout`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        tier: plan,
        plan,
        email: email?.trim() || undefined,
        success_url: `${window.location.origin}/success?session_id={CHECKOUT_SESSION_ID}`,
        cancel_url: `${window.location.origin}/#pricing`,
      }),
    });
    const data = (await res.json().catch(() => ({}))) as {
      url?: string;
      checkout_url?: string;
      error?: string;
    };
    const redirectUrl = data.url || data.checkout_url;
    if (res.ok && redirectUrl) {
      window.location.assign(redirectUrl);
      return { ok: true, url: redirectUrl, message: "Redirecting to Stripe Checkout." };
    }
    return {
      ok: false,
      message: data.error || `Checkout request returned status ${res.status}.`,
    };
  } catch (err) {
    return {
      ok: false,
      message:
        err instanceof Error
          ? `Could not reach billing service: ${err.message}`
          : "Could not reach billing service.",
    };
  }
}

export async function resendLicenceKey(email: string): Promise<ResendResult> {
  const trimmed = email.trim();
  if (!trimmed || !trimmed.includes("@")) {
    return { ok: false, message: "Enter a valid billing email address." };
  }

  const base = getWorkerBaseUrl();
  if (!base) {
    return {
      ok: false,
      message:
        "Billing service URL is not set in this local preview. In production, this sends your active Ed25519 licence key to the billing address on file, or write to support@bifolio.io.",
    };
  }

  try {
    const res = await fetch(`${base}/api/licence/resend`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email: trimmed }),
    });
    const data = (await res.json().catch(() => ({}))) as { message?: string; error?: string };
    if (res.ok) {
      return {
        ok: true,
        message:
          data.message ||
          "If an active Bifolio licence matches that address, a copy has been dispatched.",
      };
    }
    return {
      ok: false,
      message: data.error || `Licence lookup returned status ${res.status}.`,
    };
  } catch (err) {
    return {
      ok: false,
      message:
        err instanceof Error
          ? `Could not reach billing service: ${err.message}`
          : "Could not reach billing service.",
    };
  }
}

export async function retrieveLicenceBySession(sessionId: string): Promise<RetrievedLicence> {
  const base = getWorkerBaseUrl();
  if (!base) {
    return {
      ok: false,
      message:
        "Billing service URL is not configured in this local preview. Configure VITE_WORKER_URL to retrieve licences by Checkout session.",
    };
  }

  try {
    const res = await fetch(
      `${base}/api/licence/retrieve?session_id=${encodeURIComponent(sessionId)}`
    );
    const data = (await res.json().catch(() => ({}))) as {
      licence_key?: string;
      key?: string;
      tier?: string;
      seats?: number;
      email?: string;
      expires_at?: string;
      error?: string;
    };
    const key = data.licence_key || data.key;
    if (res.ok && key) {
      return {
        ok: true,
        licenceKey: key,
        tier: data.tier,
        seats: data.seats,
        email: data.email,
        expiresAt: data.expires_at,
      };
    }
    return {
      ok: false,
      message: data.error || "Licence is still finalizing. Retry in a few seconds.",
    };
  } catch (err) {
    return {
      ok: false,
      message:
        err instanceof Error
          ? `Could not retrieve licence: ${err.message}`
          : "Could not retrieve licence.",
    };
  }
}
