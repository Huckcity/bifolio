#!/usr/bin/env python3
"""Headless Playwright helper that completes a Stripe Sandbox Payment Link checkout
with the 4242 test card and returns the redirected session_id and rendered licence key."""

from __future__ import annotations

import json
import sys
import urllib.parse
from playwright.sync_api import sync_playwright


def fill_if_visible_and_empty(page, selector: str, value: str) -> None:
    loc = page.locator(selector).first
    try:
        if loc.is_visible(timeout=1200):
            current = loc.input_value(timeout=1200)
            if not current.strip():
                loc.click()
                loc.press_sequentially(value, delay=20)
    except Exception:
        pass


def main() -> int:
    if len(sys.argv) < 3:
        sys.stderr.write("usage: pay-sandbox-link.py <payment_link_url> <claim_url_prefix> [email]\n")
        return 2

    plink_url = sys.argv[1]
    claim_prefix = sys.argv[2]
    email = sys.argv[3] if len(sys.argv) > 3 else "sandbox-e2e@bifolio.example"

    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        context = browser.new_context(viewport={"width": 1280, "height": 900})
        page = context.new_page()

        page.goto(plink_url, wait_until="domcontentloaded", timeout=60000)
        page.locator("#email").wait_for(state="visible", timeout=45000)
        page.locator("#email").click()
        page.locator("#email").press_sequentially(email, delay=15)

        # Card accordion is often already expanded; check #cardNumber before clicking accordion.
        card_input = page.locator("#cardNumber")
        if not card_input.is_visible():
            accordion = page.locator('[data-testid="card-accordion-item"]')
            if accordion.count() > 0:
                accordion.first.click(force=True)
            card_input.wait_for(state="visible", timeout=20000)

        card_input.click()
        card_input.press_sequentially("4242424242424242", delay=15)

        expiry = page.locator("#cardExpiry")
        expiry.click()
        expiry.press_sequentially("1234", delay=15)

        cvc = page.locator("#cardCvc")
        cvc.click()
        cvc.press_sequentially("123", delay=15)

        fill_if_visible_and_empty(page, "#billingName", "Bifolio Sandbox QA")
        fill_if_visible_and_empty(page, "#billingPostalCode", "BT79 7HB")

        # Scroll submit button into view and click via Playwright (handles scroll + React events)
        submit = page.locator('[data-testid="hosted-payment-submit-button"], button[type="submit"]').first
        submit.wait_for(state="visible", timeout=15000)
        submit.scroll_into_view_if_needed()
        submit.click()

        try:
            page.wait_for_function(
                "prefix => window.location.href.startsWith(prefix)",
                arg=claim_prefix,
                timeout=60000,
            )
        except Exception as exc:
            # Surface any Stripe inline validation errors for quick diagnosis (no secrets).
            errs = page.evaluate(
                """() => [...document.querySelectorAll('[role="alert"], .FieldError, [aria-invalid="true"]')]
                .map(el => (el.innerText || el.id || el.name || '').trim()).filter(Boolean)"""
            )
            sys.stderr.write(f"checkout url={page.url} validation_errors={errs}\n")
            raise exc
        final_url = page.url
        parsed = urllib.parse.urlparse(final_url)
        qs = urllib.parse.parse_qs(parsed.query)
        session_id = (qs.get("session_id") or [""])[0]

        # Assert minted licence key by text content (never visibility alone).
        key_text = page.locator("#licence-key").inner_text(timeout=15000).strip()
        licence_id = page.locator("#licence-id").inner_text(timeout=15000).strip()

        browser.close()

    print(
        json.dumps(
            {
                "ok": bool(session_id and key_text.startswith("BFL1.")),
                "final_url": final_url,
                "session_id": session_id,
                "licence_id": licence_id,
                "licence_key": key_text,
            }
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
