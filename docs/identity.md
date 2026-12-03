# Bifolio Visual & Voice Identity

```identity
name: Bifolio
archetype: Bilingual Codex / Editorial Folio
palette:
  paper_bg: "#F8F5EE"        # archival paper page surface
  vellum_bg: "#FCFBF7"       # elevated folio panel surface
  ledger_bg: "#EFECE3"       # secondary table header and strip surface
  ink_primary: "#181A1F"     # ledger ink body text and primary rules (>= 15:1 on paper)
  ink_muted: "#4A4F5A"       # secondary metadata and folio captions (>= 7.5:1 on paper)
  accent_vermilion: "#B83B2A" # editorial vermilion identity accent (button/text token #A83222 >= 5.4:1 on paper)
  folio_indigo: "#2B4162"    # structural folio indigo for active rows and navigation (text token #243B53)
  pass_green: "#1F6E4A"      # passing LQA gate and verified match status (text token #1E5631)
  border_hairline: "#D6D1C4" # subtle ledger rule divider
  border_strong: "#6F747D"   # functional input and segment frame border (>= 3.0:1)
typography:
  display: "'Newsreader', Georgia, 'Iowan Old Style', 'Times New Roman', serif"
  body: "'IBM Plex Sans', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif"
  mono: "'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace"
signature_detail: "Facing-page folio section markers (§01, §02, §03) with hairline ledger rules framing editable source-left / target-right translation segments."
voice: "Exact, unhurried, proofreader-clear — like a senior localization engineer marking up a bilingual proof sheet before release."
```

## Reasoning

Bifolio's buyer is a localization engineer, technical translator, or release lead comparing source strings against target locales across XLIFF, Gettext PO, Fluent, Android XML, and Trados SDLXLIFF packages. Their trade belongs to bilingual codices, side-by-side proof sheets, typographic dictionaries, and margin annotations where a missing placeholder or wrong plural category breaks production builds.

Archival paper (`#F8F5EE`) and ledger ink (`#181A1F`) keep long bilingual editing sessions legible without harsh pure-white glare or generic dark-mode SaaS gradients. `Newsreader` gives headings editorial gravitas, `IBM Plex Sans` keeps dense multilingual UI text crisp, and `JetBrains Mono` aligns segment IDs, ICU placeholders, CLDR plural keys, and SARIF rule codes on clean columns. Editorial vermilion (`#B83B2A`, darkened to `#A83222` for WCAG AA text and primary buttons) marks primary actions and LQA defects, structural folio indigo (`#2B4162`, text token `#243B53`) highlights Bifolio's row in comparison tables and structural badges without colliding with error semantics, and pass green (`#1F6E4A`, text token `#1E5631`) marks passing gates and verified offline keys.

## Signature Detail

Every major landing and documentation band opens with a **facing-page folio section marker (`§01`, `§02`, `§03`, `§04`)** paired with hairline ledger rules (`1px solid #D6D1C4` / `#181A1F`) that frame **editable source-left / target-right translation segments**. Inline ICU and format placeholders render as monospaced tag chips inside the source column, while live LQA margin findings sit directly beside the editable target column with one-click fix suggestions.

## Accessibility & Layout Guardrails

- Body text contrast stays at or above `4.5:1` WCAG AA; functional borders and inputs stay at or above `3.0:1`.
- Never place `max-width: NNch` measure caps on paragraphs, leads, or headings; control line length through the outer layout container.
- Headings use a single visual style with plain statements or labels, avoiding split italic or accent-coloured payoff clauses.
- On mobile viewports (`<= 720px`), keep navigation unpinned (`position: static`) with `>= 44px` tap targets and zero horizontal overflow at `380px`.
- Reserve `--vermilion-soft` for LQA errors; use `--indigo-soft` with a `3px` indigo left rule to highlight Bifolio in comparison tables.
- Keep the ALGD LTD registered-office entity block strictly on `/legal/*` pages.

## Voice Do / Don't Pairs

Every pair below is drawn directly from Bifolio's live strings and customer-facing pages. Write complete, plain sentences with zero set-up-and-twist punchlines.

| Context | Say (Bifolio) | Never say |
|---|---|---|
| Hero headline | **Ship clean translations on any OS with flat annual pricing** | *Supercharge your modern localization process with next-gen CAT technology.* |
| Hero subheadline | **Edit XLIFF 2.1, PO, Fluent, Android XML, and Trados SDLXLIFF locally, catch broken ICU plurals and tags before release, and pay £290/yr per seat for unlimited words.** | *Built by engineers for modern teams who want fast WebAssembly benchmarks.* |
| Studio privacy badge | **100% local WebAssembly — files never leave your browser** | *Enterprise-grade zero-trust cloud security for your localization assets.* |
| Empty / unsupported upload state | **Could not parse segments from this file. Bifolio reads 19 localization formats including XLIFF 2.1/1.2, SDLXLIFF, MQXLIFF, PO, Fluent FTL, Android XML, Apple Strings, JSON, YAML, Properties, TMX, and TBX.** | *Oops! Something went wrong with your upload. Please try again!* |
| Live LQA gate status | **MQM 0.0 / 100 (Gate Fail) · 3 seeded defects active — edit the German target or click Apply 82% TM to watch checks pass.** | *MQM 0.0* (unexplained) or *Uh oh, we found some issues!* |
| Pricing CTA & objection line | **Buy Pro Seat (£290/yr). Signed macOS, Windows, and Linux binaries verify offline with zero telemetry and keep files on your disk. Every order includes an instant Stripe PDF invoice, a 14-day full refund, self-serve cancellation, and direct support at support@bifolio.io.** | *Unlock magical pro features today! Book a demo with our sales team.* |
| Success / key claim page | **Your Bifolio offline Ed25519 licence is ready. Download the signed release 0.1.1 binary for macOS, Windows, or Linux, export `BIFOLIO_LICENCE_KEY`, and verify locally.** | *Thanks for subscribing! Please compile the binary from source to begin.* |
