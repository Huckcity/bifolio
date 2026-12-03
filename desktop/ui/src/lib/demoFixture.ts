import type {
  BifolioDocument,
  Glossary,
  LqaReport,
  TmMatch,
} from "../types/bifolio";

export const SAMPLE_DESKTOP_DOCUMENT: BifolioDocument = {
  id: "release-proof.xlf",
  source_format: "xliff21",
  source_locale: { language: "en", region: "US" },
  target_locale: { language: "de", region: "DE" },
  files: [
    {
      id: "f1",
      original_path: "ui/workbench.ftl",
      units: [
        {
          id: "u1",
          key: "workbench.open_workspace",
          translate: true,
          segments: [
            {
              id: "s1",
              unit_id: "u1",
              source: {
                parts: [{ kind: "text", value: "Open workspace for {count} localization files." }],
              },
              target: {
                parts: [{ kind: "text", value: "Öffne Workspatz für Lokalisierungsdateien." }],
              },
              state: "translated",
              match_score: 82,
              match_origin: "tm",
            },
          ],
        },
        {
          id: "u2",
          key: "workbench.tm_indexed",
          translate: true,
          segments: [
            {
              id: "s2",
              unit_id: "u2",
              source: {
                parts: [
                  {
                    kind: "text",
                    value: "Indexed {units} translation units in local SQLite memory.",
                  },
                ],
              },
              target: {
                parts: [
                  {
                    kind: "text",
                    value: "{units} Übersetzungseinheiten im lokalen SQLite-Speicher indiziert.",
                  },
                ],
              },
              state: "reviewed",
              approved: true,
              match_score: 100,
              match_origin: "context_tm",
            },
          ],
        },
        {
          id: "u3",
          key: "workbench.lqa_gate",
          translate: true,
          segments: [
            {
              id: "s3",
              unit_id: "u3",
              source: {
                parts: [
                  {
                    kind: "text",
                    value: "Verify ICU plural rules and inline tags before shipping %s.",
                  },
                ],
              },
              target: {
                parts: [
                  {
                    kind: "text",
                    value: "ICU-Pluralregeln und Inline-Tags vor der Freigabe von %s prüfen.",
                  },
                ],
              },
              state: "translated",
              match_score: 94,
              match_origin: "tm",
            },
          ],
        },
        {
          id: "u4",
          key: "workbench.offline_licence",
          translate: true,
          segments: [
            {
              id: "s4",
              unit_id: "u4",
              source: {
                parts: [
                  {
                    kind: "text",
                    value: "Ed25519 licence keys verify offline with zero network calls.",
                  },
                ],
              },
              target: {
                parts: [
                  {
                    kind: "text",
                    value: "Ed25519-Lizenzschlüssel werden offline ohne Netzwerkzugriff geprüft.",
                  },
                ],
              },
              state: "reviewed",
              approved: true,
              match_score: 101,
              match_origin: "context_tm",
            },
          ],
        },
      ],
    },
  ],
};

export const SAMPLE_GLOSSARY: Glossary = {
  name: "Bifolio Editorial Termbase (TBX v3)",
  source_locale: { language: "en" },
  entries: [
    {
      id: "c1",
      domain: "ui",
      definition: "Local bilingual project folder containing localization assets.",
      terms: [
        { locale: { language: "en" }, term: "workspace", case_sensitive: false, forbidden: false },
        {
          locale: { language: "de" },
          term: "Arbeitsbereich",
          case_sensitive: false,
          forbidden: false,
        },
        {
          locale: { language: "de" },
          term: "Workspatz",
          case_sensitive: false,
          forbidden: true,
        },
      ],
    },
    {
      id: "c2",
      domain: "cat",
      definition: "Bilingual pair stored in SQLite translation memory.",
      terms: [
        {
          locale: { language: "en" },
          term: "translation units",
          case_sensitive: false,
          forbidden: false,
        },
        {
          locale: { language: "de" },
          term: "Übersetzungseinheiten",
          case_sensitive: false,
          forbidden: false,
        },
      ],
    },
  ],
};

export const SAMPLE_TM_MATCHES: TmMatch[] = [
  {
    unit_id: "tu-82",
    source: { parts: [{ kind: "text", value: "Open workspace for {count} project files." }] },
    target: {
      parts: [{ kind: "text", value: "Arbeitsbereich für {count} Lokalisierungsdateien öffnen." }],
    },
    score: 88,
    band: "fuzzy_85_94",
    origin: "tm",
    diff_hints: ["project -> localization"],
  },
  {
    unit_id: "tu-74",
    source: { parts: [{ kind: "text", value: "Open workspace settings" }] },
    target: { parts: [{ kind: "text", value: "Arbeitsbereich-Einstellungen öffnen" }] },
    score: 71,
    band: "fuzzy_50_74",
    origin: "tm",
  },
];

export const SAMPLE_LQA_REPORT: LqaReport = {
  document_id: "release-proof.xlf",
  source_locale: { language: "en", region: "US" },
  target_locale: { language: "de", region: "DE" },
  checked_segments: 4,
  checked_words: 35,
  issues: [
    {
      rule_id: "LQA-ICU-003",
      category: "placeholder",
      mqm: "accuracy.omission",
      severity: "error",
      file_id: "f1",
      unit_id: "u1",
      segment_id: "s1",
      message: "Missing required placeholder '{count}' in German target segment.",
      source_excerpt: "{count}",
      target_excerpt: "Öffne Workspatz für Lokalisierungsdateien.",
      suggestion: "Arbeitsbereich für {count} Lokalisierungsdateien öffnen.",
      penalty_weight: 5,
    },
    {
      rule_id: "LQA-TERM-002",
      category: "terminology",
      mqm: "terminology.inconsistent_use",
      severity: "error",
      file_id: "f1",
      unit_id: "u1",
      segment_id: "s1",
      message: "Forbidden term 'Workspatz' used for source term 'workspace' (approved: 'Arbeitsbereich').",
      source_excerpt: "workspace",
      target_excerpt: "Workspatz",
      suggestion: "Arbeitsbereich für {count} Lokalisierungsdateien öffnen.",
      penalty_weight: 5,
    },
  ],
  counts_by_severity: { error: 2 },
  counts_by_category: { placeholder: 1, terminology: 1 },
  mqm_score: 71.4,
  passed: false,
};
