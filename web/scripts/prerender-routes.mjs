import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const webRoot = path.resolve(__dirname, "..");
const distDir = path.join(webRoot, "dist");
const routeMetaPath = path.join(webRoot, "src", "lib", "route-meta.json");

const routeMeta = JSON.parse(fs.readFileSync(routeMetaPath, "utf-8"));
const baseHtml = fs.readFileSync(path.join(distDir, "index.html"), "utf-8");

function escapeAttr(str) {
  return String(str)
    .replaceAll("&", "&amp;")
    .replaceAll('"', "&quot;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
}

const SOFTWARE_APP_LD = {
  "@context": "https://schema.org",
  "@type": "SoftwareApplication",
  name: "Bifolio",
  applicationCategory: "DeveloperApplication",
  operatingSystem: "macOS, Linux, Windows, WebAssembly",
  softwareVersion: "0.3.0",
  url: "https://bifolio.io/",
  downloadUrl: "https://github.com/Huckcity/bifolio/releases/latest",
  image: "https://bifolio.io/og-image.png",
  description:
    "Local-first localization software, XLIFF 2.1 editor, SQLite translation memory, ICU/CLDR 49 validator, and 44-rule automated LQA for macOS, Linux, Windows, and browser WebAssembly.",
  offers: [
    {
      "@type": "Offer",
      name: "Free",
      price: "0",
      priceCurrency: "GBP",
      url: "https://bifolio.io/studio/",
    },
    {
      "@type": "Offer",
      name: "Pro Seat",
      price: "290",
      priceCurrency: "GBP",
      url: "https://bifolio.io/#pricing",
    },
    {
      "@type": "Offer",
      name: "Team (5-Seat Packs)",
      price: "990",
      priceCurrency: "GBP",
      url: "https://bifolio.io/#pricing",
    },
    {
      "@type": "Offer",
      name: "Site (50 Seats)",
      price: "3900",
      priceCurrency: "GBP",
      url: "https://bifolio.io/#pricing",
    },
  ],
};

const FAQ_BY_ROUTE = {
  "/": [
    {
      q: "Do files uploaded to Bifolio Browser Studio leave my device?",
      a: "No. Bifolio Browser Studio runs compiled Rust WebAssembly locally in your browser tab so localization files never leave your device.",
    },
    {
      q: "Which operating systems does Bifolio support?",
      a: "Bifolio ships signed native 0.3.0 desktop installers (.dmg, .msi, .deb, .AppImage) and CLI binaries for macOS (Apple Silicon and Intel), Linux (x64 and arm64 musl), and Windows (x64), plus Browser WebAssembly Studio and a single-binary Team TMS server.",
    },
    {
      q: "Are there any per-word or target locale fees?",
      a: "No. Every paid tier (Pro £290/yr, Team £990/yr per 5-seat pack up to 45 seats, Site 50 seats £3,900/yr) includes unlimited words, unlimited locales, an instant Stripe invoice, and a 14-day full refund.",
    },
  ],
  "/tms": [
    {
      q: "How do teams run the Bifolio Team TMS server?",
      a: "Launch the single bifolio-server binary on macOS, Linux, or Windows with a local SQLite WAL database file and the static web folder. Translators and reviewers open /tms directly in their browser.",
    },
    {
      q: "Does the Team TMS sync edits in real time?",
      a: "Yes. Connected collaborators in the same project receive segment updates, review approvals, and segment focus markers over authenticated tenant-scoped WebSockets.",
    },
    {
      q: "Which localization formats and standards are supported?",
      a: "Import and export lossless OASIS XLIFF 2.1, SDLXLIFF, MQXLIFF, Gettext PO, Mozilla Fluent, Android XML, Apple Strings, JSON, YAML, TMX 1.4b memories, and ISO 30042 TBX v3 glossaries.",
    },
  ],
  "/xliff-editor": [
    {
      q: "Are my XLIFF files uploaded to a server?",
      a: "No. Bifolio Browser Studio executes compiled Rust WebAssembly locally inside your browser tab with zero server uploads.",
    },
    {
      q: "Which XLIFF versions and dialects are supported?",
      a: "Bifolio supports OASIS XLIFF 2.1, XLIFF 2.0, XLIFF 1.2, RWS Trados .sdlxliff, and memoQ .mqxliff while preserving inline tags and skeletons.",
    },
    {
      q: "What happens if my XLIFF file has more than 500 segments?",
      a: "Free Browser Studio inspects the first 500 segments immediately. Pro Seat (£290/yr) unlocks unlimited files, local SQLite TMX memory, and batch SARIF checks.",
    },
    {
      q: "Can I validate XLIFF files automatically on GitHub?",
      a: "Yes. The Bifolio CLI emits SARIF 2.1.0 reports with deterministic exit codes so broken tags or ICU plurals stop a release before merge.",
    },
  ],
  "/vs-trados": [
    {
      q: "Can I open .sdlxliff files on Apple Silicon Mac without Parallels?",
      a: "Yes. Bifolio ships notarised Apple Silicon and Intel macOS binaries plus a local Browser Studio that opens .sdlxliff files directly.",
    },
    {
      q: "Does Bifolio keep SDL confirmation states and inline tags?",
      a: "Yes. Draft, Translated, and ApprovedTranslation states, match percentages, locked flags, and inline tags are imported directly from SDLXLIFF metadata.",
    },
    {
      q: "How do I bring my existing SDLTM translation memories?",
      a: "Export your memory as TMX 1.4b and run bifolio tm-import to index 100k+ segments into a local SQLite WAL database on your disk.",
    },
    {
      q: "Is there a risk-free way to test on my own files?",
      a: "Test your own .sdlxliff file free in Browser Studio with zero server uploads, and every paid annual licence includes a 14-day full refund.",
    },
  ],
  "/vs-lokalise-crowdin": [
    {
      q: "How do teams collaborate without a vendor cloud?",
      a: "Team (£990/yr per 5-seat pack, scaling up to 45 seats at checkout) and Site (£3,900/yr for 50 seats) include a single-binary Web CAT server with shared SQLite WAL translation memory and HTML/TSV review packs.",
    },
    {
      q: "Can we import Lokalise JSON and Crowdin bundles?",
      a: "Yes. Bifolio reads Lokalise JSON exports and Crowdin crowdin.yml project bundles alongside XLIFF, Gettext PO, Fluent, Android XML, and Apple Strings.",
    },
    {
      q: "How does automated quality gating work with GitHub?",
      a: "Run bifolio lqa --sarif in GitHub Actions to catch broken ICU plurals, dropped placeholders, missing inline tags, and forbidden glossary terms in 32.1 ms.",
    },
    {
      q: "Are there hidden overage fees when adding new languages?",
      a: "No. Every paid Bifolio tier includes unlimited words, unlimited string keys, and unlimited target locales for a flat annual fee.",
    },
  ],
  "/icu-plural-checker": [
    {
      q: "Which Unicode CLDR version does Bifolio use?",
      a: "Bifolio implements Unicode CLDR 49.0.0 cardinal and ordinal plural rules across 334 locale groups, verified at 100.0% across all 12,280 official CLDR tests.",
    },
    {
      q: "Does it catch missing Polish, Arabic, or Russian plural branches?",
      a: "Yes. Automated LQA rule LQA-ICU-002 checks that every target ICU plural block includes all required CLDR 49 categories for the target locale.",
    },
    {
      q: "Does Bifolio support both ICU MessageFormat 1 and MessageFormat 2?",
      a: "Yes. The parser validates ICU MessageFormat 1 (545/545 FormatJS parity), MessageFormat 2 syntax, and Mozilla Fluent 1.0 (.ftl).",
    },
    {
      q: "Can I run ICU checks locally without sending strings to a cloud tool?",
      a: "Yes. Use the free Browser Studio ICU Sandbox locally in WebAssembly or install the signed macOS, Linux, and Windows CLI binary.",
    },
  ],
};

function buildJsonLd(route) {
  const blocks = [SOFTWARE_APP_LD];
  const faqs = FAQ_BY_ROUTE[route];
  if (faqs && faqs.length > 0) {
    blocks.push({
      "@context": "https://schema.org",
      "@type": "FAQPage",
      mainEntity: faqs.map((item) => ({
        "@type": "Question",
        name: item.q,
        acceptedAnswer: {
          "@type": "Answer",
          text: item.a,
        },
      })),
    });
  }
  return blocks
    .map((block) => `    <script type="application/ld+json">${JSON.stringify(block)}</script>`)
    .join("\n");
}

function renderHtmlForRoute(route, meta) {
  const canonicalUrl = `https://bifolio.io${route === "/" ? "/" : `${route}/`}`;
  let html = baseHtml;

  html = html.replace(/<title>[\s\S]*?<\/title>/i, `<title>${escapeAttr(meta.title)}</title>`);
  html = html.replace(
    /<meta\s+name="description"\s+content="[^"]*"\s*\/?>/i,
    `<meta name="description" content="${escapeAttr(meta.description)}" />`
  );
  html = html.replace(
    /<link\s+rel="canonical"\s+href="[^"]*"\s*\/?>/i,
    `<link rel="canonical" href="${canonicalUrl}" />`
  );
  html = html.replace(
    /<meta\s+property="og:title"\s+content="[^"]*"\s*\/?>/i,
    `<meta property="og:title" content="${escapeAttr(meta.ogTitle)}" />`
  );
  html = html.replace(
    /<meta\s+property="og:description"\s+content="[^"]*"\s*\/?>/i,
    `<meta property="og:description" content="${escapeAttr(meta.ogDescription)}" />`
  );
  html = html.replace(
    /<meta\s+property="og:url"\s+content="[^"]*"\s*\/?>/i,
    `<meta property="og:url" content="${canonicalUrl}" />`
  );
  html = html.replace(
    /<meta\s+name="twitter:title"\s+content="[^"]*"\s*\/?>/i,
    `<meta name="twitter:title" content="${escapeAttr(meta.ogTitle)}" />`
  );
  html = html.replace(
    /<meta\s+name="twitter:description"\s+content="[^"]*"\s*\/?>/i,
    `<meta name="twitter:description" content="${escapeAttr(meta.ogDescription)}" />`
  );

  // Strip any existing json-ld block then inject route-specific json-ld
  html = html.replace(/\s*<script type="application\/ld\+json">[\s\S]*?<\/script>/gi, "");
  html = html.replace("</head>", `${buildJsonLd(route)}\n  </head>`);
  return html;
}

let written = 0;
for (const [route, meta] of Object.entries(routeMeta)) {
  const html = renderHtmlForRoute(route, meta);
  if (route === "/") {
    fs.writeFileSync(path.join(distDir, "index.html"), html, "utf-8");
    fs.writeFileSync(path.join(distDir, "404.html"), html, "utf-8");
  } else {
    const subDir = path.join(distDir, route.replace(/^\/+/, ""));
    fs.mkdirSync(subDir, { recursive: true });
    fs.writeFileSync(path.join(subDir, "index.html"), html, "utf-8");
  }
  written += 1;
}

console.log(`Prerendered ${written} routes (+ 404.html) into ${distDir}`);
