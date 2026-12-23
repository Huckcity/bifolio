/**
 * Storage abstraction for Bifolio billing state:
 * - Cloudflare KV (`KvStorageBackend`)
 * - Cloudflare D1 (`D1StorageBackend`)
 * - In-memory store (`MemoryStorageBackend`) for local dev & unit tests.
 */

import type { LicenceClaims } from "./crypto.ts";

export interface KvLike {
  get(key: string): Promise<string | null>;
  put(key: string, value: string, options?: { expirationTtl?: number }): Promise<void>;
}

export interface D1StatementLike {
  bind(...values: unknown[]): D1StatementLike;
  first<T = Record<string, unknown>>(): Promise<T | null>;
  run(): Promise<unknown>;
}

export interface D1Like {
  prepare(query: string): D1StatementLike;
}

export interface LicenceRecord {
  licence_id: string;
  licence_key: string;
  claims: LicenceClaims;
  tier: "pro" | "team" | "site";
  status: "active" | "past_due" | "canceled";
  active: boolean;
  revoked: boolean;
  revoked_at?: string;
  revocation_reason?: string;
  stripe_session_id?: string;
  stripe_subscription_id?: string;
  stripe_customer_id?: string;
  holder_email: string;
  holder_org?: string;
  created_at: string;
  updated_at: string;
}

export interface ResendAuditEntry {
  email: string;
  licence_ids: string[];
  dispatched_at: string;
  delivery_mode: "email" | "dev_memory";
}

export interface StorageBackend {
  getJson<T>(key: string): Promise<T | null>;
  putJson<T>(key: string, value: T): Promise<void>;
}

export class MemoryStorageBackend implements StorageBackend {
  readonly data: Map<string, string>;

  constructor() {
    this.data = new Map<string, string>();
  }

  async getJson<T>(key: string): Promise<T | null> {
    const raw = this.data.get(key);
    return raw ? (JSON.parse(raw) as T) : null;
  }

  async putJson<T>(key: string, value: T): Promise<void> {
    this.data.set(key, JSON.stringify(value));
  }
}

export class KvStorageBackend implements StorageBackend {
  readonly kv: KvLike;

  constructor(kv: KvLike) {
    this.kv = kv;
  }

  async getJson<T>(key: string): Promise<T | null> {
    const raw = await this.kv.get(key);
    return raw ? (JSON.parse(raw) as T) : null;
  }

  async putJson<T>(key: string, value: T): Promise<void> {
    await this.kv.put(key, JSON.stringify(value));
  }
}

export class D1StorageBackend implements StorageBackend {
  readonly db: D1Like;

  constructor(db: D1Like) {
    this.db = db;
  }

  async getJson<T>(key: string): Promise<T | null> {
    const row = await this.db
      .prepare("SELECT value FROM bifolio_kv WHERE key = ?1")
      .bind(key)
      .first<{ value: string }>();
    return row ? (JSON.parse(row.value) as T) : null;
  }

  async putJson<T>(key: string, value: T): Promise<void> {
    await this.db
      .prepare(
        "INSERT INTO bifolio_kv (key, value, updated_at) VALUES (?1, ?2, ?3) " +
          "ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
      )
      .bind(key, JSON.stringify(value), new Date().toISOString())
      .run();
  }
}

export class LicenceRepository {
  readonly backend: StorageBackend;

  constructor(backend: StorageBackend) {
    this.backend = backend;
  }

  async hasProcessedEvent(eventId: string): Promise<boolean> {
    const existing = await this.backend.getJson<{ processed_at: string }>(`event:${eventId}`);
    return existing !== null;
  }

  async markEventProcessed(eventId: string, eventType: string): Promise<void> {
    await this.backend.putJson(`event:${eventId}`, {
      event_id: eventId,
      event_type: eventType,
      processed_at: new Date().toISOString(),
    });
  }

  async saveRecord(record: LicenceRecord): Promise<void> {
    await this.backend.putJson(`licence:${record.licence_id}`, record);
    if (record.stripe_session_id) {
      await this.backend.putJson(`session:${record.stripe_session_id}`, {
        licence_id: record.licence_id,
      });
    }
    if (record.stripe_subscription_id) {
      await this.backend.putJson(`sub:${record.stripe_subscription_id}`, {
        licence_id: record.licence_id,
      });
    }
    if (record.stripe_customer_id) {
      await this.backend.putJson(`cust:${record.stripe_customer_id}`, {
        licence_id: record.licence_id,
      });
    }
    const emailKey = `email:${record.holder_email.trim().toLowerCase()}`;
    const existingIds = (await this.backend.getJson<string[]>(emailKey)) ?? [];
    if (!existingIds.includes(record.licence_id)) {
      existingIds.push(record.licence_id);
      await this.backend.putJson(emailKey, existingIds);
    }
  }

  async findById(licenceId: string): Promise<LicenceRecord | null> {
    return this.backend.getJson<LicenceRecord>(`licence:${licenceId}`);
  }

  async findBySessionId(sessionId: string): Promise<LicenceRecord | null> {
    const ref = await this.backend.getJson<{ licence_id: string }>(`session:${sessionId}`);
    return ref ? this.findById(ref.licence_id) : null;
  }

  async findBySubscriptionId(subscriptionId: string): Promise<LicenceRecord | null> {
    const ref = await this.backend.getJson<{ licence_id: string }>(`sub:${subscriptionId}`);
    return ref ? this.findById(ref.licence_id) : null;
  }

  async findByCustomerId(customerId: string): Promise<LicenceRecord | null> {
    const ref = await this.backend.getJson<{ licence_id: string }>(`cust:${customerId}`);
    return ref ? this.findById(ref.licence_id) : null;
  }

  async findByEmail(email: string): Promise<LicenceRecord[]> {
    const ids = (await this.backend.getJson<string[]>(`email:${email.trim().toLowerCase()}`)) ?? [];
    const records: LicenceRecord[] = [];
    for (const id of ids) {
      const rec = await this.findById(id);
      if (rec) records.push(rec);
    }
    return records;
  }

  /** How many times this address was sent its keys since `since` (ISO time). */
  async countResends(email: string, since: string): Promise<number> {
    const log = await this.backend.getJson<ResendAuditEntry[]>(`resend:${email.trim().toLowerCase()}`);
    return (log ?? []).filter((entry) => entry.dispatched_at >= since).length;
  }

  async recordResend(entry: ResendAuditEntry): Promise<void> {
    const key = `resend:${entry.email.trim().toLowerCase()}`;
    const log = (await this.backend.getJson<ResendAuditEntry[]>(key)) ?? [];
    log.push(entry);
    await this.backend.putJson(key, log);
  }
}
