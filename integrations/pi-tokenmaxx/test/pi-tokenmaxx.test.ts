import { describe, expect, test } from "bun:test";
import { chmodSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import piTokenmaxx, {
  activate,
  createPiTokenmaxxExtension,
  STATUS_KEY,
} from "../index.ts";
import {
  fetchQuotaJson,
  parsePromptCommandArgs,
  parseQuotaCommandArgs,
  resolveCcstatBin,
  type CommandResult,
  type CommandRunner,
  type PiCommandDefinition,
  type PiExtensionAPI,
  type PiExtensionContext,
  type PiToolDefinition,
  type QuotaAlertsResponse,
  type QuotaSnapshot,
  runBoundedCommand,
} from "../lib/quota.ts";

function sampleSnapshot(): QuotaSnapshot {
  return {
    schema_version: 1,
    generated_at: "2026-12-11T08:00:00Z",
    stale_after_secs: 60,
    from_cache: true,
    buckets: [
      {
        id: "zai:tokens:7d",
        provider: "zai",
        account: "default",
        group: null,
        window_label: "7d",
        window_minutes: 10080,
        used_pct: 3.0,
        remaining_pct: 97.0,
        resets_at: "2026-12-13T10:00:00Z",
        resets_in_secs: 2 * 86400 + 2 * 3600,
        credits_balance: null,
        plan_type: "pro",
        source: "zai_coding_plan_api",
        fetched_at: "2026-12-11T08:00:00Z",
        pacing: {
          time_elapsed_pct: 70.0,
          time_remaining_pct: 30.0,
          surplus_pct: 67.0,
          burn_multiplier_needed: 3.2,
          state: "push_hard",
          recommendation:
            "zai 7d resets in 2d 2h with 97% left; push flagship / fast mode",
          suggested_action: "push_flagship_fast",
        },
      },
      {
        id: "antigravity:gemini-5h",
        provider: "antigravity",
        account: "default",
        group: "Gemini Models",
        window_label: "5h",
        window_minutes: 300,
        used_pct: 15.0,
        remaining_pct: 85.0,
        resets_at: "2026-12-11T11:30:00Z",
        resets_in_secs: 3 * 3600 + 30 * 60,
        credits_balance: 500.25,
        plan_type: "pro",
        source: "antigravity_agy_cli",
        fetched_at: "2026-12-11T08:00:00Z",
        pacing: {
          time_elapsed_pct: 30.0,
          time_remaining_pct: 70.0,
          surplus_pct: 15.0,
          burn_multiplier_needed: 1.21,
          state: "on_pace",
          recommendation: "antigravity 5h on pace",
          suggested_action: "maintain",
        },
      },
    ],
    alerts: [
      {
        alert_id: "zai:tokens:7d:push_hard",
        bucket_id: "zai:tokens:7d",
        provider: "zai",
        account: "default",
        window_label: "7d",
        state: "push_hard",
        suggested_action: "push_flagship_fast",
        headline: "[PUSH!] zai 7d (97% left, resets in 2d 2h)",
        detail:
          "zai 7d resets in 2d 2h with 97% left; push flagship / fast mode",
        remaining_pct: 97.0,
        resets_at: "2026-12-13T10:00:00Z",
        emitted_at: "2026-12-11T08:00:00Z",
      },
    ],
    provider_errors: [
      {
        provider: "cliproxy",
        message: "hub timeout",
        retryable: true,
      },
    ],
  };
}

function createFakePi() {
  const commands = new Map<string, PiCommandDefinition>();
  const tools = new Map<string, PiToolDefinition>();
  const handlers = new Map<
    string,
    Array<(event: unknown, ctx: PiExtensionContext) => Promise<void> | void>
  >();
  const notifications: Array<{
    message: string;
    level?: "info" | "warning" | "error";
  }> = [];
  const statuses: Array<{ key: string; text: string | undefined }> = [];

  const api: PiExtensionAPI = {
    registerCommand(name, def) {
      commands.set(name, def);
    },
    registerTool(def) {
      tools.set(def.name, def);
    },
    on(event, handler) {
      const list = handlers.get(event) ?? [];
      list.push(handler);
      handlers.set(event, list);
    },
  };

  const ctx: PiExtensionContext = {
    ui: {
      notify(message, level) {
        notifications.push({ message, level });
      },
      setStatus(key, text) {
        statuses.push({ key, text });
      },
    },
  };

  const emit = async (eventName: string) => {
    for (const fn of handlers.get(eventName) ?? []) {
      await fn({}, ctx);
    }
  };

  return { api, ctx, commands, tools, handlers, notifications, statuses, emit };
}

describe("pi-tokenmaxx extension", () => {
  test("exports activate and default registration with command, tool, and hooks", () => {
    expect(activate).toBe(piTokenmaxx);
    const fake = createFakePi();
    piTokenmaxx(fake.api);

    expect(fake.commands.has("quota")).toBe(true);
    expect(fake.tools.has("get_quota_status")).toBe(true);
    expect(fake.handlers.has("session_start")).toBe(true);
    expect(fake.handlers.has("turn_end")).toBe(true);
    expect(fake.handlers.has("session_shutdown")).toBe(true);
  });

  test("parseQuotaCommandArgs handles provider aliases, flags, and unknown tokens", () => {
    expect(parseQuotaCommandArgs("")).toEqual({
      provider: "all",
      noCache: false,
      alertsOnly: false,
      unknownTokens: [],
    });
    expect(parseQuotaCommandArgs("agy --fresh --alerts")).toEqual({
      provider: "antigravity",
      noCache: true,
      alertsOnly: true,
      unknownTokens: [],
    });
    expect(parseQuotaCommandArgs("--provider z.ai --no-cache")).toEqual({
      provider: "zai",
      noCache: true,
      alertsOnly: false,
      unknownTokens: [],
    });
    expect(parseQuotaCommandArgs("--bogus")).toEqual({
      provider: "all",
      noCache: false,
      alertsOnly: false,
      unknownTokens: ["--bogus"],
    });
  });

  test("/quota command renders report, alerts, and supports filtering", async () => {
    const calls: Array<{ bin: string; args: readonly string[] }> = [];
    const snap = sampleSnapshot();
    const alertsPayload: QuotaAlertsResponse = {
      schema_version: 1,
      generated_at: "2026-12-11T08:00:00Z",
      from_cache: false,
      alerts: snap.alerts,
      provider_errors: [],
    };

    const runner: CommandRunner = async (bin, args) => {
      calls.push({ bin, args });
      if (args.includes("--statusline")) {
        return {
          ok: true,
          code: 0,
          stdout: "zai 7d 97% left (2d 2h) [PUSH!]",
          stderr: "",
        };
      }
      if (args.includes("--alerts-only")) {
        return {
          ok: true,
          code: 0,
          stdout: JSON.stringify(alertsPayload),
          stderr: "",
        };
      }
      return {
        ok: true,
        code: 0,
        stdout: JSON.stringify(snap),
        stderr: "",
      };
    };

    const fake = createFakePi();
    createPiTokenmaxxExtension({ runner, ccstatBin: "/mock/ccstat" })(fake.api);
    const cmd = fake.commands.get("quota")!;

    // Completions
    const comps = cmd.getArgumentCompletions!("z");
    expect(comps.some((c) => c.value === "zai")).toBe(true);

    // Filtered fresh call
    await cmd.handler("zai --fresh", fake.ctx);
    expect(calls[0].args).toEqual([
      "quota",
      "--provider",
      "zai",
      "--no-cache",
      "--json",
    ]);
    expect(fake.notifications[0].level).toBe("warning");
    expect(fake.notifications[0].message).toContain("Tokenmaxx Quota · 2 bucket(s)");
    expect(fake.notifications[0].message).toContain("Push flagship / fast mode");
    expect(fake.notifications[0].message).toContain("Credits: antigravity");
    expect(fake.notifications[0].message).toContain("! cliproxy: hub timeout");

    // Alerts-only mode
    await cmd.handler("--alerts", fake.ctx);
    expect(calls.some((c) => c.args.includes("--alerts-only"))).toBe(true);
    expect(fake.notifications[1].message).toContain("Tokenmaxx Alerts (1)");

    // Invalid arg hint
    await cmd.handler("unknown-arg", fake.ctx);
    expect(fake.notifications[2].level).toBe("warning");
    expect(fake.notifications[2].message).toContain("Usage: /quota");
  });

  test("get_quota_status tool returns structured snapshot and alerts responses", async () => {
    const snap = sampleSnapshot();
    const runner: CommandRunner = async (_bin, args) => {
      if (args.includes("--alerts-only")) {
        return {
          ok: true,
          code: 0,
          stdout: JSON.stringify({
            schema_version: 1,
            generated_at: "2026-12-11T08:00:00Z",
            from_cache: true,
            alerts: snap.alerts,
            provider_errors: [],
          }),
          stderr: "",
        };
      }
      return { ok: true, code: 0, stdout: JSON.stringify(snap), stderr: "" };
    };

    const fake = createFakePi();
    createPiTokenmaxxExtension({ runner })(fake.api);
    const tool = fake.tools.get("get_quota_status")!;

    const fullRes = await tool.execute("t1", { provider: "all", no_cache: false });
    expect(fullRes.details.ok).toBe(true);
    expect(fullRes.details.bucket_count).toBe(2);
    expect(fullRes.details.alert_count).toBe(1);
    expect(fullRes.details.recommended_action).toBe("push_flagship_fast");
    expect(fullRes.content[0].text).toContain("zai · 7d (pro)");

    const alertsRes = await tool.execute("t2", { alerts_only: true });
    expect(alertsRes.details.ok).toBe(true);
    expect(alertsRes.details.alerts_only).toBe(true);
    expect(alertsRes.details.alert_count).toBe(1);
    expect(alertsRes.details.recommended_action).toBe("push_flagship_fast");
  });

  test("missing ccstat binary and invalid JSON fail gracefully without throwing", async () => {
    const missingRunner: CommandRunner = async () => ({
      ok: false,
      code: "ENOENT",
      stdout: "",
      stderr: "spawn ccstat ENOENT",
      missingBinary: true,
    });

    const fakeMissing = createFakePi();
    createPiTokenmaxxExtension({ runner: missingRunner, ccstatBin: "ccstat" })(
      fakeMissing.api,
    );

    const toolRes = await fakeMissing.tools
      .get("get_quota_status")!
      .execute("t3", {});
    expect(toolRes.details.ok).toBe(false);
    expect(toolRes.details.missing_binary).toBe(true);
    expect(toolRes.content[0].text).toContain("Install `ccstat`");

    await fakeMissing.commands.get("quota")!.handler("", fakeMissing.ctx);
    expect(fakeMissing.notifications[0].level).toBe("error");
    expect(fakeMissing.notifications[0].message).toContain("not found");

    // Invalid JSON output
    const badJsonRunner: CommandRunner = async () => ({
      ok: true,
      code: 0,
      stdout: "{broken",
      stderr: "",
    });
    const fakeBad = createFakePi();
    createPiTokenmaxxExtension({ runner: badJsonRunner })(fakeBad.api);
    const badTool = await fakeBad.tools.get("get_quota_status")!.execute("t4", {});
    expect(badTool.details.ok).toBe(false);
    expect(String(badTool.details.error)).toContain("Invalid JSON");
  });

  test("statusline refreshes asynchronously with throttling and clears on shutdown", async () => {
    let clockMs = 1_000_000;
    let statusCalls = 0;

    const runner: CommandRunner = async () => {
      statusCalls += 1;
      return {
        ok: true,
        code: 0,
        stdout: `zai 7d 97% left [PUSH!] #${statusCalls}\n`,
        stderr: "",
      } satisfies CommandResult;
    };

    const fake = createFakePi();
    createPiTokenmaxxExtension({
      runner,
      minRefreshIntervalMs: 30_000,
      now: () => clockMs,
    })(fake.api);

    // First session_start kicks off async refresh
    await fake.emit("session_start");
    await new Promise((r) => setTimeout(r, 15));
    expect(statusCalls).toBe(1);
    expect(fake.statuses.some((s) => s.key === STATUS_KEY && s.text?.includes("#1"))).toBe(
      true,
    );

    // turn_end 5s later is throttled -> reuses cached #1 status without spawning CLI
    clockMs += 5_000;
    await fake.emit("turn_end");
    await new Promise((r) => setTimeout(r, 15));
    expect(statusCalls).toBe(1);

    // turn_end 35s later exceeds 30s cooldown -> refreshes cleanly (#2)
    clockMs += 35_000;
    await fake.emit("turn_end");
    await new Promise((r) => setTimeout(r, 15));
    expect(statusCalls).toBe(2);
    expect(fake.statuses.some((s) => s.text?.includes("#2"))).toBe(true);

    // session_shutdown clears status key
    await fake.emit("session_shutdown");
    expect(fake.statuses[fake.statuses.length - 1]).toEqual({
      key: STATUS_KEY,
      text: undefined,
    });
  });

  test("resolveCcstatBin honors CCSTAT_BIN and checks PATH + Cargo/local fallbacks across OSes", () => {
    expect(resolveCcstatBin({ CCSTAT_BIN: "/custom/ccstat", PATH: "" })).toBe(
      "/custom/ccstat",
    );

    const darwinBin = "/Users/tester/.cargo/bin/ccstat";
    expect(
      resolveCcstatBin(
        { PATH: "/usr/bin:/bin", HOME: "/Users/tester" },
        {
          platform: "darwin",
          homeDir: "/Users/tester",
          existsSync: (p) => p === darwinBin,
        },
      ),
    ).toBe(darwinBin);

    const winBin = join("C:\\Users\\tester", ".cargo", "bin", "ccstat.exe");
    expect(
      resolveCcstatBin(
        { Path: "C:\\Windows\\System32", USERPROFILE: "C:\\Users\\tester" },
        {
          platform: "win32",
          homeDir: "C:\\Users\\tester",
          existsSync: (p) => p === winBin,
        },
      ),
    ).toBe(winBin);

    expect(
      resolveCcstatBin(
        { PATH: "" },
        { platform: "linux", homeDir: "/home/tester", existsSync: () => false },
      ),
    ).toBe("ccstat");
  });

  test("runBoundedCommand executes real fake ccstat script cleanly", async () => {
    const tmp = mkdtempSync(join(tmpdir(), "pi-tokenmaxx-test-"));
    const fakeBin = join(tmp, "ccstat");
    const snap = sampleSnapshot();

    writeFileSync(
      fakeBin,
      `#!/usr/bin/env node
const args = process.argv.slice(2);
if (args.includes("--statusline")) {
  process.stdout.write("zai 7d 97% left (2d 2h) [PUSH!]\\n");
} else {
  process.stdout.write(${JSON.stringify(JSON.stringify(snap))});
}
`,
      "utf8",
    );
    chmodSync(fakeBin, 0o755);

    try {
      const res = await fetchQuotaJson(runBoundedCommand, {
        ccstatBin: fakeBin,
        timeoutMs: 3000,
      });
      expect(res.ok).toBe(true);
      if (res.ok) {
        expect(res.data.buckets).toHaveLength(2);
        expect(res.data.alerts).toHaveLength(1);
      }

      const missing = await fetchQuotaJson(runBoundedCommand, {
        ccstatBin: join(tmp, "nonexistent-ccstat"),
        timeoutMs: 1000,
      });
      expect(missing.ok).toBe(false);
      if (!missing.ok) {
        expect(missing.missingBinary).toBe(true);
      }
    } finally {
      rmSync(tmp, { recursive: true, force: true });
    }
  });

  test("parsePromptCommandArgs recognises prompt actions only", () => {
    expect(parsePromptCommandArgs("prompt")).toBe("render");
    expect(parsePromptCommandArgs("  PROMPT   Edit ")).toBe("edit");
    expect(parsePromptCommandArgs("prompt reset")).toBe("reset");
    expect(parsePromptCommandArgs("prompt path")).toBe("path");
    expect(parsePromptCommandArgs("prompt nope")).toBe("invalid");
    expect(parsePromptCommandArgs("claude --fresh")).toBeNull();
    expect(parsePromptCommandArgs("")).toBeNull();
  });

  test("/quota prompt fills the input box and prompt edit saves through ccstat", async () => {
    const calls: Array<readonly string[]> = [];
    let template = "Default:\n{{targets}}\n";
    let custom = false;
    const runner: CommandRunner = async (_bin, args) => {
      calls.push(args);
      const joined = args.join(" ");
      if (joined === "quota prompt") {
        return { ok: true, code: 0, stdout: "Go:\n- zai (default/7d): 97% left\n", stderr: "" };
      }
      if (joined === "--json quota prompt show") {
        return {
          ok: true,
          code: 0,
          stdout: JSON.stringify({
            template_path: "/cfg/ccstat/tokenmaxx-prompt.md",
            custom,
            template,
            default_template: "Default:\n{{targets}}\n",
          }),
          stderr: "",
        };
      }
      if (args[2] === "set") {
        template = String(args[3]).replace(/^--text=/, "");
        custom = true;
        return { ok: true, code: 0, stdout: "", stderr: "Saved" };
      }
      if (joined === "quota prompt reset") {
        custom = false;
        return { ok: true, code: 0, stdout: "", stderr: "" };
      }
      return { ok: false, code: 2, stdout: "", stderr: `unexpected ${joined}` };
    };

    const fake = createFakePi();
    let editorText = "";
    const editorCalls: Array<{ title: string; prefill?: string }> = [];
    let nextEdit: string | undefined = "-- Spend it --\n{{targets}}";
    fake.ctx.ui.setEditorText = (text) => {
      editorText = text;
    };
    fake.ctx.ui.editor = async (title, prefill) => {
      editorCalls.push({ title, prefill });
      return nextEdit;
    };
    fake.ctx.ui.confirm = async () => true;

    createPiTokenmaxxExtension({ runner, ccstatBin: "/mock/ccstat" })(fake.api);
    const cmd = fake.commands.get("quota")!;

    expect(cmd.getArgumentCompletions!("prompt e").map((o) => o.value)).toEqual(["prompt edit"]);

    await cmd.handler("prompt", fake.ctx);
    expect(editorText).toBe("Go:\n- zai (default/7d): 97% left");

    await cmd.handler("prompt edit", fake.ctx);
    expect(editorCalls[0]!.prefill).toBe("Default:\n{{targets}}\n");
    // Text starting with "-" goes through --text= so clap doesn't read it as a flag.
    expect(calls.some((a) => a[3] === "--text=-- Spend it --\n{{targets}}")).toBe(true);
    expect(template).toBe("-- Spend it --\n{{targets}}");
    expect(fake.notifications.at(-1)!.message).toContain("Kickoff prompt saved");

    nextEdit = undefined;
    await cmd.handler("prompt edit", fake.ctx);
    expect(fake.notifications.at(-1)!.message).toBe("Kickoff prompt unchanged.");

    nextEdit = "No placeholder here";
    await cmd.handler("prompt edit", fake.ctx);
    expect(fake.notifications.at(-1)!.level).toBe("warning");

    await cmd.handler("prompt reset", fake.ctx);
    expect(custom).toBe(false);
    expect(fake.notifications.at(-1)!.message).toBe("Kickoff prompt reset to the default.");

    await cmd.handler("prompt path", fake.ctx);
    expect(fake.notifications.at(-1)!.message).toContain("/cfg/ccstat/tokenmaxx-prompt.md");

    await cmd.handler("prompt bogus", fake.ctx);
    expect(fake.notifications.at(-1)!.level).toBe("warning");
  });
});
