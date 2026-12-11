import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { execFile } from "node:child_process";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

import {
  MAX_T3_PROMPT_LEN,
  buildT3DeepLink,
  buildT3WebhookPayload,
  runT3AlertFlow,
  signWebhookPayload,
  validateT3WebhookUrl,
} from "../lib/t3-alert.mjs";

const execFileAsync = promisify(execFile);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const BIN_PATH = path.resolve(__dirname, "..", "bin", "t3-tokenmaxx-alert.mjs");

function sampleAlert() {
  return {
    alert_id: "codex:default:5h:push_hard",
    bucket_id: "codex:default:5h",
    provider: "codex",
    account: "default",
    window_label: "5h",
    state: "push_hard",
    suggested_action: "push_flagship_fast",
    headline: "[PUSH!] codex 5h (88% left, resets in 42m)",
    detail: "codex 5h has 88% left before reset in 42m; push flagship / fast mode",
    remaining_pct: 88,
    resets_at: "2026-12-11T08:42:00Z",
    emitted_at: "2026-12-11T08:00:00Z",
  };
}

test("buildT3DeepLink clamps prompts at 8000 chars and lowercases provider", () => {
  const longPrompt = "A".repeat(9500);
  const link = buildT3DeepLink({
    prompt: longPrompt,
    provider: "CODEX",
    model: "gpt-6.2-sol",
    repo: "/tmp/repo",
  });
  const parsed = new URL(link);
  assert.equal(parsed.protocol, "t3code:");
  assert.equal(parsed.hostname, "new");
  assert.equal(parsed.searchParams.get("prompt").length, MAX_T3_PROMPT_LEN);
  assert.equal(parsed.searchParams.get("provider"), "codex");
  assert.equal(parsed.searchParams.get("model"), "gpt-6.2-sol");
});

test("validateT3WebhookUrl accepts local and T3 Connect hook paths and rejects legacy paths", () => {
  assert.equal(
    validateT3WebhookUrl("http://127.0.0.1:3773/api/hooks/task-123/tok-456"),
    "http://127.0.0.1:3773/api/hooks/task-123/tok-456",
  );
  assert.equal(
    validateT3WebhookUrl("https://relay.example.com/v1/hooks/tun-1/task-2/tok-3"),
    "https://relay.example.com/v1/hooks/tun-1/task-2/tok-3",
  );
  assert.throws(() => validateT3WebhookUrl("https://relay.example.com/webhooks/only-token"));
});

test("runT3AlertFlow signs and POSTs verified webhook payload and tracks T3-owned cooldown", async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "t3-alert-test-"));
  const stateFile = path.join(tmp, "t3-alerts.json");
  const alert = sampleAlert();
  const received = [];

  let responseStatus = 500;
  const server = http.createServer((req, res) => {
    let body = "";
    req.setEncoding("utf8");
    req.on("data", (chunk) => {
      body += chunk;
    });
    req.on("end", () => {
      received.push({ url: req.url, headers: req.headers, body });
      res.writeHead(responseStatus, { "Content-Type": "application/json" });
      res.end(JSON.stringify({ ok: responseStatus < 400 }));
    });
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address();
  const webhookUrl = `http://127.0.0.1:${port}/api/hooks/task_abc/secret_tok`;

  const ccstatStdout = JSON.stringify({
    schema_version: 1,
    generated_at: "2026-12-11T08:00:00Z",
    alerts: [alert],
  });

  try {
    // 1. Dry-run evaluates without POSTing or persisting state
    const dryRes = await runT3AlertFlow({
      ccstatBin: "/fake/ccstat",
      webhookUrl,
      statePath: stateFile,
      dryRun: true,
      execCommand: async () => ({ ok: true, code: 0, stdout: ccstatStdout, stderr: "" }),
    });
    assert.equal(dryRes.ok, true);
    assert.equal(dryRes.alertsTriggered.length, 1);
    assert.equal(dryRes.payload.event, "ccstat.quota.alerts");
    assert.match(dryRes.payload.deep_link, /^t3code:\/\/new\?/);
    assert.equal(received.length, 0);
    assert.equal(fs.existsSync(stateFile), false);

    // 2. Failed POST (HTTP 500) must NOT record cooldown state
    const failRes = await runT3AlertFlow({
      ccstatBin: "/fake/ccstat",
      webhookUrl,
      webhookSecret: "hmac-secret",
      statePath: stateFile,
      execCommand: async () => ({ ok: true, code: 0, stdout: ccstatStdout, stderr: "" }),
    });
    assert.equal(failRes.ok, false);
    assert.equal(failRes.delivered, false);
    assert.equal(failRes.webhookStatus, 500);
    assert.equal(fs.existsSync(stateFile), false);

    // 3. Successful POST (HTTP 200) verifies HMAC signature and records state
    responseStatus = 200;
    const okRes = await runT3AlertFlow({
      ccstatBin: "/fake/ccstat",
      webhookUrl,
      webhookSecret: "hmac-secret",
      statePath: stateFile,
      nowMs: Date.parse("2026-12-11T08:01:00Z"),
      execCommand: async () => ({ ok: true, code: 0, stdout: ccstatStdout, stderr: "" }),
    });
    assert.equal(okRes.ok, true);
    assert.equal(okRes.delivered, true);
    assert.equal(okRes.webhookStatus, 200);
    assert.equal(fs.existsSync(stateFile), true);

    const reqEntry = received[received.length - 1];
    assert.equal(reqEntry.url, "/api/hooks/task_abc/secret_tok");
    assert.equal(
      reqEntry.headers["x-tokenmaxx-signature"],
      signWebhookPayload(reqEntry.body, "hmac-secret"),
    );

    // 4. Subsequent check within 30m cooldown skips POST
    const prevCount = received.length;
    const coolRes = await runT3AlertFlow({
      ccstatBin: "/fake/ccstat",
      webhookUrl,
      statePath: stateFile,
      nowMs: Date.parse("2026-12-11T08:05:00Z"),
      execCommand: async () => ({ ok: true, code: 0, stdout: ccstatStdout, stderr: "" }),
    });
    assert.equal(coolRes.alertsTriggered.length, 0);
    assert.equal(received.length, prevCount);
  } finally {
    await new Promise((resolve) => server.close(resolve));
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test("CLI dry-run prints webhook payload and t3code://new link", async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "t3-cli-test-"));
  const fakeCcstat = path.join(tmp, "ccstat");
  const alert = sampleAlert();

  fs.writeFileSync(
    fakeCcstat,
    `#!/usr/bin/env node
process.stdout.write(${JSON.stringify(JSON.stringify({ schema_version: 1, alerts: [alert] }))});
`,
    "utf8",
  );
  fs.chmodSync(fakeCcstat, 0o755);

  try {
    const { stdout } = await execFileAsync(BIN_PATH, ["--dry-run"], {
      env: { ...process.env, CCSTAT_BIN: fakeCcstat, T3_TOKENMAXX_STATE_PATH: path.join(tmp, "s.json") },
    });
    const out = JSON.parse(stdout);
    assert.equal(out.alerts, 1);
    assert.equal(out.payload.event, "ccstat.quota.alerts");
    assert.match(out.payload.deep_link, /^t3code:\/\/new\?/);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
