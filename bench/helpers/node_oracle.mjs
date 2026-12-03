#!/usr/bin/env node
/**
 * Independent external JS/Node oracle for Bifolio judges:
 *  - cldr-plurals: extracts official CLDR 49 cardinal & ordinal test vectors
 *  - icu-parse-batch: evaluates ICU messages with @formatjs/icu-messageformat-parser
 *  - fluent-parse-batch: evaluates .ftl sources/files with @fluent/syntax
 */

import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const nodeModulesDir = path.resolve(__dirname, "..", "tools", "node-judges", "node_modules");
const require = createRequire(path.join(nodeModulesDir, "_anchor.js"));

function readStdin() {
  return fs.readFileSync(0, "utf8");
}

/**
 * Expand CLDR @integer / @decimal sample tokens like:
 *   "0, 1, 2~16, 100, 1000, ..."
 *   "0.0~1.5, 10.0, 100.0, ..."
 *   "1c6, 2c6" (compact decimal notation - skip 'c' scientific/compact tokens if non-plain)
 */
function expandCldrSamples(ruleStr) {
  const out = [];
  const sampleParts = ruleStr.split(/@(integer|decimal)/);
  // sampleParts: [condition, "integer", "...", "decimal", "..."]
  for (let i = 1; i + 1 < sampleParts.length; i += 2) {
    const sampleKind = sampleParts[i];
    const body = sampleParts[i + 1];
    const tokens = body
      .split(",")
      .map((t) => t.trim())
      .filter((t) => t && t !== "…" && t !== "...");

    for (const tok of tokens) {
      // Skip compact exponent notation like 1c6 (not plain decimal numbers)
      if (/[cCeE]/.test(tok)) continue;
      if (tok.includes("~")) {
        const [startStr, endStr] = tok.split("~").map((s) => s.trim());
        if (!startStr || !endStr) continue;
        if (sampleKind === "integer" && /^\d+$/.test(startStr) && /^\d+$/.test(endStr)) {
          const a = Number(startStr);
          const b = Number(endStr);
          if (b - a <= 25) {
            for (let n = a; n <= b; n++) out.push(String(n));
          } else {
            out.push(startStr, String(a + 1), String(Math.floor((a + b) / 2)), endStr);
          }
        } else {
          // Decimal range e.g. 0.1~0.9 or 1.0~1.5
          out.push(startStr, endStr);
          const m1 = startStr.match(/^(\d+)\.(\d+)$/);
          const m2 = endStr.match(/^(\d+)\.(\d+)$/);
          if (m1 && m2 && m1[2].length === m2[2].length) {
            const fracLen = m1[2].length;
            const scale = 10 ** fracLen;
            const a = Math.round(Number(startStr) * scale);
            const b = Math.round(Number(endStr) * scale);
            if (b > a + 1 && b - a <= 15) {
              const mid = Math.floor((a + b) / 2);
              out.push((mid / scale).toFixed(fracLen));
            }
          }
        }
      } else if (/^\d+(\.\d+)?$/.test(tok)) {
        out.push(tok);
      }
    }
  }
  return Array.from(new Set(out));
}

function cmdCldrPlurals() {
  const pluralsJson = require("cldr-core/supplemental/plurals.json");
  const ordinalsJson = require("cldr-core/supplemental/ordinals.json");

  const datasets = [
    { kind: "cardinal", table: pluralsJson.supplemental["plurals-type-cardinal"] },
    { kind: "ordinal", table: ordinalsJson.supplemental["plurals-type-ordinal"] },
  ];

  const cases = [];
  for (const { kind, table } of datasets) {
    for (const [locale, rules] of Object.entries(table)) {
      const expected = {};
      for (const [key, ruleStr] of Object.entries(rules)) {
        const match = key.match(/^pluralRule-count-(zero|one|two|few|many|other)$/);
        if (!match) continue;
        const category = match[1];
        const samples = expandCldrSamples(ruleStr);
        for (const n of samples) {
          expected[n] = category;
        }
      }
      const values = Object.keys(expected);
      if (values.length > 0) {
        cases.push({ locale, kind, values, expected });
      }
    }
  }
  process.stdout.write(JSON.stringify({ total_locales: cases.length, cases }));
}

function collectFormatJsPlaceholders(ast, out) {
  for (const node of ast) {
    // FormatJS TYPE enum:
    // 0 literal, 1 argument, 2 number, 3 date, 4 time, 5 select, 6 plural, 7 pound, 8 tag
    if (node.type === 1 || node.type === 2 || node.type === 3 || node.type === 4) {
      if (node.value) out.add(node.value);
    } else if (node.type === 5 || node.type === 6) {
      if (node.value) out.add(node.value);
      if (node.options) {
        for (const opt of Object.values(node.options)) {
          if (opt && Array.isArray(opt.value)) {
            collectFormatJsPlaceholders(opt.value, out);
          }
        }
      }
    } else if (node.type === 8) {
      if (Array.isArray(node.children)) {
        collectFormatJsPlaceholders(node.children, out);
      }
    }
  }
}

function cmdIcuParseBatch() {
  const { parse } = require("@formatjs/icu-messageformat-parser");
  const lines = readStdin().split(/\r?\n/).filter((l) => l.trim().length > 0);
  const results = [];

  for (const line of lines) {
    const item = JSON.parse(line);
    try {
      const ast = parse(item.message, { ignoreTag: false, requiresOtherClause: true });
      const vars = new Set();
      collectFormatJsPlaceholders(ast, vars);
      results.push({
        id: item.id,
        ok: true,
        variables: Array.from(vars).sort(),
        error: null,
      });
    } catch (err) {
      results.push({
        id: item.id,
        ok: false,
        variables: [],
        error: String(err && err.message ? err.message : err),
      });
    }
  }
  process.stdout.write(JSON.stringify({ results }));
}

function collectFluentVars(node, out) {
  if (!node || typeof node !== "object") return;
  if (node.type === "VariableReference" && node.id && node.id.name) {
    out.add(node.id.name);
  }
  for (const val of Object.values(node)) {
    if (Array.isArray(val)) {
      for (const el of val) collectFluentVars(el, out);
    } else if (val && typeof val === "object") {
      collectFluentVars(val, out);
    }
  }
}

function cmdFluentParseBatch() {
  const { parse } = require("@fluent/syntax");
  const lines = readStdin().split(/\r?\n/).filter((l) => l.trim().length > 0);
  const results = [];

  for (const line of lines) {
    const item = JSON.parse(line);
    const src = item.source !== undefined ? item.source : fs.readFileSync(item.path, "utf8");
    const resource = parse(src, { withSpans: false });
    const messages = [];
    const terms = [];
    let junkCount = 0;

    for (const entry of resource.body) {
      if (entry.type === "Message") {
        const vars = new Set();
        collectFluentVars(entry, vars);
        const attrs = (entry.attributes || []).map((a) => a.id.name).sort();
        messages.push({
          id: entry.id.name,
          has_value: entry.value !== null && entry.value !== undefined,
          attributes: attrs,
          variables: Array.from(vars).sort(),
        });
      } else if (entry.type === "Term") {
        const attrs = (entry.attributes || []).map((a) => a.id.name).sort();
        terms.push({
          id: "-" + entry.id.name,
          attributes: attrs,
        });
      } else if (entry.type === "Junk") {
        junkCount += 1;
      }
    }

    results.push({
      id: item.id,
      ok: junkCount === 0,
      junk_count: junkCount,
      messages,
      terms,
    });
  }
  process.stdout.write(JSON.stringify({ results }));
}

const subcmd = process.argv[2];
if (subcmd === "cldr-plurals") {
  cmdCldrPlurals();
} else if (subcmd === "icu-parse-batch") {
  cmdIcuParseBatch();
} else if (subcmd === "fluent-parse-batch") {
  cmdFluentParseBatch();
} else {
  console.error(`Unknown subcommand: ${subcmd}`);
  process.exit(2);
}
