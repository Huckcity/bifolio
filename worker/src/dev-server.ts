/**
 * Local Node 22+ dev harness executing the exact Cloudflare Worker `handleRequest` handler.
 * Reads configuration strictly from environment variables (never writes or logs secrets).
 */

import http from "node:http";
import { handleRequest } from "./index.ts";
import type { WorkerEnv } from "./index.ts";
import { MemoryStorageBackend } from "./store.ts";

const port = Number(process.env.PORT || 8787);
const host = process.env.HOST || "127.0.0.1";
const store = new MemoryStorageBackend();

const env: WorkerEnv = {
  STRIPE_KEY: process.env.STRIPE_KEY || "via-proxy",
  STRIPE_CONTEXT: process.env.STRIPE_CONTEXT || "",
  STRIPE_API: process.env.STRIPE_API || "http://127.0.0.1:12111",
  STRIPE_WEBHOOK_SECRET: process.env.STRIPE_WEBHOOK_SECRET || "",
  ALLOW_LIVE_STRIPE: process.env.ALLOW_LIVE_STRIPE || "0",
  ED25519_PRIVATE_KEY_HEX: process.env.ED25519_PRIVATE_KEY_HEX || "",
  LICENCE_KEY_ID: process.env.LICENCE_KEY_ID || "dev-1",
  STRIPE_PRICE_PRO: process.env.STRIPE_PRICE_PRO || "",
  STRIPE_PRICE_TEAM: process.env.STRIPE_PRICE_TEAM || "",
  STRIPE_PRICE_SITE: process.env.STRIPE_PRICE_SITE || "",
  PLANS: process.env.PLANS || "",
  PUBLIC_BASE_URL: process.env.PUBLIC_BASE_URL || `http://${host}:${port}`,
  BILLING_PORTAL_URL: process.env.BILLING_PORTAL_URL || "",
  RESEND_EMAIL_WEBHOOK: process.env.RESEND_EMAIL_WEBHOOK || "",
  __memoryStore: store,
};

const server = http.createServer(async (req, res) => {
  try {
    const chunks: Buffer[] = [];
    for await (const chunk of req) {
      chunks.push(typeof chunk === "string" ? Buffer.from(chunk) : chunk);
    }
    const rawBody = Buffer.concat(chunks);
    const url = `http://${host}:${port}${req.url || "/"}`;

    const headers = new Headers();
    for (const [k, v] of Object.entries(req.headers)) {
      if (Array.isArray(v)) {
        for (const item of v) headers.append(k, item);
      } else if (v !== undefined) {
        headers.set(k, v);
      }
    }

    const webReq = new Request(url, {
      method: req.method || "GET",
      headers,
      body: req.method === "GET" || req.method === "HEAD" ? undefined : rawBody,
    });

    const webRes = await handleRequest(webReq, env);
    res.statusCode = webRes.status;
    webRes.headers.forEach((value, key) => {
      res.setHeader(key, value);
    });
    const outBuf = Buffer.from(await webRes.arrayBuffer());
    res.end(outBuf);
  } catch (err) {
    res.statusCode = 500;
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify({ ok: false, error: err instanceof Error ? err.message : String(err) }));
  }
});

server.listen(port, host, () => {
  console.log(`bifolio-billing-worker dev server listening on http://${host}:${port}`);
});

for (const sig of ["SIGINT", "SIGTERM"] as const) {
  process.on(sig, () => {
    server.close(() => process.exit(0));
  });
}
