# Research: Choose source-backed display and alert integration points for tokenmaxx in Herdr and T3 Code

> ⚠ **This run is PARTIAL.** Only the findings listed as *supported* are source-backed; everything else is a lead or a gap. Do not present this as completed research.

## Goal

Choose source-backed display and alert integration points for tokenmaxx in Herdr and T3 Code

## Status

- **partial** (Required questions remain unsatisfied.)
- Questions satisfied: 4/5; supported findings: 97
- Candidates discovered: 80; read: 80

## Summary

Run `run_choose_herdr_t3_source_backed_1796977634855_f72faa46` found 97 source-backed finding(s) across 4 satisfied question(s). A supported finding means only that the cited file states the quoted text at the cited line; read it in context before relying on it.

## Findings by question

### q1 — Which manifest events drive pane labels, and which manifest actions open popups or deliver alerts in public Herdr plugins?

- Status: **satisfied** (required)
- Supported:
  - **shunia/herdr-pane-index** `herdr-plugin.toml`:87 — `command = ["python3", "pane-index.py"]` ([link](https://github.com/shunia/herdr-pane-index/blob/49dd2a944a8f664b38cebfa248d7ec2d1e2f4a36/herdr-plugin.toml#L87)) — pane-index.py _(pinned 49dd2a9)_
  - **shunia/herdr-pane-index** `pane-index.py`:451 — `def derive_label(pane_id, current, positions, settings, titles, has_agent,` ([link](https://github.com/shunia/herdr-pane-index/blob/49dd2a944a8f664b38cebfa248d7ec2d1e2f4a36/pane-index.py#L451)) — derive_label _(pinned 49dd2a9)_
  - **rapidpro/rapidpro** `temba/msgs/views.py`:784 — `system_label, label = (None, None) if export_all else self.derive_label()` ([link](https://github.com/rapidpro/rapidpro/blob/c9ded54f04a6020c65a190ac5d641f0b982aa470/temba/msgs/views.py#L784)) — derive_label _(pinned c9ded54)_
  - **0x7067/claude-jev** `scripts/observed.py`:261 — `def derive_label(tools: list[dict], s: dict) -> str:` ([link](https://github.com/0x7067/claude-jev/blob/3eb26b8829a6780795851fbd520fcdad36086010/scripts/observed.py#L261)) — derive_label _(pinned 3eb26b8)_
  - **alivecontext/alive** `plugins/alive/skills/demo/lib.py`:44 — `# time. Import it lazily so test code that exercises 'derive_label' /` ([link](https://github.com/alivecontext/alive/blob/1b57e14c8259937377c7fcd4acb85470d98453de/plugins/alive/skills/demo/lib.py#L44)) — derive_label _(pinned 1b57e14)_
  - **vjeantet/herdr-palette** `scripts/fetch-or-build.sh`:169 — `echo "herdr-palette: installed prebuilt v$version ($triple), verified SHA-256.$ahead_note"` ([link](https://github.com/vjeantet/herdr-palette/blob/dd39f0ee966a1f80894dd34e9f2c6354321352b0/scripts/fetch-or-build.sh#L169)) — herdr-palette _(pinned dd39f0e)_
- Leads (not proof):
  - timmaffett/herdr_plugin_survey `llm_memory/skills/session-workspace-management.md` — pane-index.py: states the signals, but not in a source file this fact can count (implemented scope)
  - mourix/VCThunder `src/launcher.c` — derive_label: states the signals, but not in a source file this fact can count (implemented scope)
  - team-alembic/flicker `lib/flicker/providers/routes.ex` — derive_label: states the signals, but not in a source file this fact can count (implemented scope)
  - timmaffett/herdr_plugin_survey `llm_memory/skills/session-workspace-management.md` — herdr-palette: states the signals, but not in a source file this fact can count (implemented scope)

### q2 — How does upstream Herdr load plugin event hooks, select the IPC socket, resolve sidebar tokens and render notifications?

- Status: **satisfied** (required)
- Supported:
  - **herdrdev/herdr** `src/app/api/plugins/manifest.rs`:29 — `events: Vec<RawPluginManifestEventHook>,` ([link](https://github.com/herdrdev/herdr/blob/fc0f99a5c54e40e60270c4f91c20ebaef03bb924/src/app/api/plugins/manifest.rs#L29)) — RawPluginManifestEventHook _(pinned fc0f99a)_
  - **Acture/teaser** `src/runtime/herdr/src/app/api/plugins/manifest.rs`:29 — `events: Vec<RawPluginManifestEventHook>,` ([link](https://github.com/Acture/teaser/blob/5062d10f6c992557a158932d5516786f0ab0befd/src/runtime/herdr/src/app/api/plugins/manifest.rs#L29)) — RawPluginManifestEventHook _(pinned 5062d10)_
  - **aj-omanai/1st** `herdr/src/app/api/plugins/manifest.rs`:29 — `events: Vec<RawPluginManifestEventHook>,` ([link](https://github.com/aj-omanai/1st/blob/6eea4894299d5371c00c11f1f6dec2f7c0076253/herdr/src/app/api/plugins/manifest.rs#L29)) — RawPluginManifestEventHook _(pinned 6eea489)_
  - **Allternit/allternit-platform** `factory/pane/src/app/api/plugins/manifest.rs`:29 — `events: Vec<RawPluginManifestEventHook>,` ([link](https://github.com/Allternit/allternit-platform/blob/ada09bbe631cdb0314ef57ea11b9833324e2d4a0/factory/pane/src/app/api/plugins/manifest.rs#L29)) — RawPluginManifestEventHook _(pinned ada09bb)_
  - **caelum0x/recoder.xyz** `apps/desktop/engines/loom/src/app/api/plugins/manifest.rs`:29 — `events: Vec<RawPluginManifestEventHook>,` ([link](https://github.com/caelum0x/recoder.xyz/blob/1abf63b0de64a5d263923699ebfa230657c244f7/apps/desktop/engines/loom/src/app/api/plugins/manifest.rs#L29)) — RawPluginManifestEventHook _(pinned 1abf63b)_
  - **dzevs/zynk** `src/app/api/plugins/manifest.rs`:31 — `events: Vec<RawPluginManifestEventHook>,` ([link](https://github.com/dzevs/zynk/blob/590c0f821cfc4e264c92bc911ccd2af35d9575c1/src/app/api/plugins/manifest.rs#L31)) — RawPluginManifestEventHook _(pinned 590c0f8)_
  - **flockr-sh/flockr** `src/app/api/plugins/manifest.rs`:31 — `events: Vec<RawPluginManifestEventHook>,` ([link](https://github.com/flockr-sh/flockr/blob/835d96b152e680572c08d3a462e8403d64de1c1f/src/app/api/plugins/manifest.rs#L31)) — RawPluginManifestEventHook _(pinned 835d96b)_
  - **herdrdev/herdr** `src/server/socket_paths.rs`:115 — `let derived = derive_client_socket_from_api_socket(Path::new("/tmp/custom-api"));` ([link](https://github.com/herdrdev/herdr/blob/fc0f99a5c54e40e60270c4f91c20ebaef03bb924/src/server/socket_paths.rs#L115)) — derive_client_socket_from_api_socket _(pinned fc0f99a)_
  - **Acture/teaser** `src/runtime/herdr/src/server/socket_paths.rs`:115 — `let derived = derive_client_socket_from_api_socket(Path::new("/tmp/custom-api"));` ([link](https://github.com/Acture/teaser/blob/5062d10f6c992557a158932d5516786f0ab0befd/src/runtime/herdr/src/server/socket_paths.rs#L115)) — derive_client_socket_from_api_socket _(pinned 5062d10)_
  - **aj-omanai/1st** `herdr/src/server/socket_paths.rs`:123 — `let derived = derive_client_socket_from_api_socket(Path::new("/tmp/custom-api"));` ([link](https://github.com/aj-omanai/1st/blob/6eea4894299d5371c00c11f1f6dec2f7c0076253/herdr/src/server/socket_paths.rs#L123)) — derive_client_socket_from_api_socket _(pinned 6eea489)_
  - **Allternit/allternit-platform** `factory/pane/src/server/socket_paths.rs`:115 — `let derived = derive_client_socket_from_api_socket(Path::new("/tmp/custom-api"));` ([link](https://github.com/Allternit/allternit-platform/blob/ada09bbe631cdb0314ef57ea11b9833324e2d4a0/factory/pane/src/server/socket_paths.rs#L115)) — derive_client_socket_from_api_socket _(pinned ada09bb)_
  - **caelum0x/recoder.xyz** `apps/desktop/engines/loom/src/server/socket_paths.rs`:115 — `let derived = derive_client_socket_from_api_socket(Path::new("/tmp/custom-api"));` ([link](https://github.com/caelum0x/recoder.xyz/blob/1abf63b0de64a5d263923699ebfa230657c244f7/apps/desktop/engines/loom/src/server/socket_paths.rs#L115)) — derive_client_socket_from_api_socket _(pinned 1abf63b)_
  - **dzevs/zynk** `src/server/socket_paths.rs`:129 — `let derived = derive_client_socket_from_api_socket(Path::new("/tmp/custom-api"));` ([link](https://github.com/dzevs/zynk/blob/590c0f821cfc4e264c92bc911ccd2af35d9575c1/src/server/socket_paths.rs#L129)) — derive_client_socket_from_api_socket _(pinned 590c0f8)_
  - **flockr-sh/flockr** `src/server/socket_paths.rs`:115 — `let derived = derive_client_socket_from_api_socket(Path::new("/tmp/custom-api"));` ([link](https://github.com/flockr-sh/flockr/blob/835d96b152e680572c08d3a462e8403d64de1c1f/src/server/socket_paths.rs#L115)) — derive_client_socket_from_api_socket _(pinned 835d96b)_
  - **herdrdev/herdr** `src/config.rs`:32 — `AgentSidebarToken, AgentsSidebarConfig, SidebarConfig, SidebarTokenStyle,` ([link](https://github.com/herdrdev/herdr/blob/fc0f99a5c54e40e60270c4f91c20ebaef03bb924/src/config.rs#L32)) — SidebarTokenStyle _(pinned fc0f99a)_
  - **dzevs/zynk** `src/config/sidebar.rs`:148 — `token =[REDACTED] (token, SidebarTokenStyle::default()),` ([link](https://github.com/dzevs/zynk/blob/590c0f821cfc4e264c92bc911ccd2af35d9575c1/src/config/sidebar.rs#L148)) — SidebarTokenStyle _(pinned 590c0f8)_
  - **flockr-sh/flockr** `src/config/sidebar.rs`:169 — `_ => Some(SidebarTokenStyle::default()),` ([link](https://github.com/flockr-sh/flockr/blob/835d96b152e680572c08d3a462e8403d64de1c1f/src/config/sidebar.rs#L169)) — SidebarTokenStyle _(pinned 835d96b)_
  - **herdrdev/herdr** `src/client/shell/notifications.rs`:180 — `pub(super) fn render_visible_notification(` ([link](https://github.com/herdrdev/herdr/blob/fc0f99a5c54e40e60270c4f91c20ebaef03bb924/src/client/shell/notifications.rs#L180)) — render_visible_notification _(pinned fc0f99a)_
  - **Acture/teaser** `src/runtime/herdr/src/client/shell/notifications.rs`:180 — `pub(super) fn render_visible_notification(` ([link](https://github.com/Acture/teaser/blob/5062d10f6c992557a158932d5516786f0ab0befd/src/runtime/herdr/src/client/shell/notifications.rs#L180)) — render_visible_notification _(pinned 5062d10)_
  - **Allternit/allternit-platform** `factory/pane/src/client/shell/notifications.rs`:180 — `pub(super) fn render_visible_notification(` ([link](https://github.com/Allternit/allternit-platform/blob/ada09bbe631cdb0314ef57ea11b9833324e2d4a0/factory/pane/src/client/shell/notifications.rs#L180)) — render_visible_notification _(pinned ada09bb)_
  - **flockr-sh/flockr** `src/client/shell/notifications.rs`:180 — `pub(super) fn render_visible_notification(` ([link](https://github.com/flockr-sh/flockr/blob/835d96b152e680572c08d3a462e8403d64de1c1f/src/client/shell/notifications.rs#L180)) — render_visible_notification _(pinned 835d96b)_

### q3 — How does pingdotgg/t3code fetch, configure and render provider usage limits and deliver desktop alerts?

- Status: **satisfied** (required)
- Supported:
  - **pingdotgg/t3code** `apps/web/src/components/usage/UsageLimits.tsx`:424 — `usageLimitSources: config.usageLimitSources?.flatMap((source) => {` ([link](https://github.com/pingdotgg/t3code/blob/9077b8374bb4c98568042239f2dec4fe78589396/apps/web/src/components/usage/UsageLimits.tsx#L424)) — usageLimitSources _(pinned 9077b83)_
  - **bluethenics/adcode** `apps/server/src/usage/UsageLimitSources.ts`:189 — `const readSource = Effect.fn("UsageLimitSources.readSource")(function* (` ([link](https://github.com/bluethenics/adcode/blob/e1f056ccd183d8ba2ee9b6390f7d369adf260882/apps/server/src/usage/UsageLimitSources.ts#L189)) — usageLimitSources _(pinned e1f056c)_
  - **krl-gr/upcomputer** `apps/server/src/usage/UsageLimitSources.ts`:269 — `Stream.map((settings) => settings.usageLimitSources),` ([link](https://github.com/krl-gr/upcomputer/blob/9647e64ba95986efb93500b56e16c2f3509eaf5a/apps/server/src/usage/UsageLimitSources.ts#L269)) — usageLimitSources _(pinned 9647e64)_
  - **phoiex/AAAAGENT** `t3-source/apps/server/src/usage/UsageLimitSources.ts`:185 — `export const layer = Layer.effect(UsageLimitSources, make);` ([link](https://github.com/phoiex/AAAAGENT/blob/2b8863d8f39e6e6fa57de61757528b982b5e870b/t3-source/apps/server/src/usage/UsageLimitSources.ts#L185)) — usageLimitSources _(pinned 2b8863d)_
  - **Absterrg0/circe** `apps/server/src/usage/UsageLimitSources.ts`:185 — `export const layer = Layer.effect(UsageLimitSources, make);` ([link](https://github.com/Absterrg0/circe/blob/fa33fa1b2893fa354ef5185c65e27dd7f687eac5/apps/server/src/usage/UsageLimitSources.ts#L185)) — usageLimitSources _(pinned fa33fa1)_
  - **Absterrg0/Kurambit** `apps/server/src/usage/UsageLimitSources.ts`:169 — `export const layer = Layer.effect(UsageLimitSources, make);` ([link](https://github.com/Absterrg0/Kurambit/blob/703f97c955c3ebffc9c620f0555d8968072c0825/apps/server/src/usage/UsageLimitSources.ts#L169)) — usageLimitSources _(pinned 703f97c)_
  - **amywork777/studio** `apps/server/src/usage/UsageLimitSources.ts`:202 — `Stream.map((settings) => settings.usageLimitSources),` ([link](https://github.com/amywork777/studio/blob/f27781279de31dc207547e407b3cebf4370ab48c/apps/server/src/usage/UsageLimitSources.ts#L202)) — usageLimitSources _(pinned f277812)_
  - **anton-abyzov/specwithcode** `apps/server/src/usage/UsageLimitSources.ts`:176 — `const adoptLocalHub = Effect.fn("UsageLimitSources.adoptLocalHub")(function* (` ([link](https://github.com/anton-abyzov/specwithcode/blob/f639e777fa1210970218712df5c8f50797028072/apps/server/src/usage/UsageLimitSources.ts#L176)) — usageLimitSources _(pinned f639e77)_
  - **ashakirzianov/t3code-extensible-bach** `apps/server/src/usage/UsageLimitSources.ts`:190 — `export const layer = Layer.effect(UsageLimitSources, make);` ([link](https://github.com/ashakirzianov/t3code-extensible-bach/blob/fad39b924c0ba65c1571a8d5e647e90cd08e82cc/apps/server/src/usage/UsageLimitSources.ts#L190)) — usageLimitSources _(pinned fad39b9)_
  - **pingdotgg/t3code** `apps/web/src/components/usage/UsageLimits.tsx`:397 — `export function UsageLimitsSection({` ([link](https://github.com/pingdotgg/t3code/blob/9077b8374bb4c98568042239f2dec4fe78589396/apps/web/src/components/usage/UsageLimits.tsx#L397)) — UsageLimitsSection _(pinned 9077b83)_
  - **anton-abyzov/specwithcode** `apps/web/src/components/usage/UsageLimitsSection.tsx`:41 — `export function UsageLimitsSection({` ([link](https://github.com/anton-abyzov/specwithcode/blob/f639e777fa1210970218712df5c8f50797028072/apps/web/src/components/usage/UsageLimitsSection.tsx#L41)) — UsageLimitsSection _(pinned f639e77)_
  - **pingdotgg/t3code** `apps/web/src/threadNotifications.ts`:81 — `void bridge?.setNotificationBadge({ count, image }).catch(() => undefined);` ([link](https://github.com/pingdotgg/t3code/blob/9077b8374bb4c98568042239f2dec4fe78589396/apps/web/src/threadNotifications.ts#L81)) — setNotificationBadge _(pinned 9077b83)_
  - **krl-gr/upcomputer** `apps/web/src/threadNotifications.ts`:81 — `void bridge?.setNotificationBadge({ count, image }).catch(() => undefined);` ([link](https://github.com/krl-gr/upcomputer/blob/9647e64ba95986efb93500b56e16c2f3509eaf5a/apps/web/src/threadNotifications.ts#L81)) — setNotificationBadge _(pinned 9647e64)_
  - **goat-si/goat** `apps/web/src/threadNotifications.ts`:87 — `void legacyBridge?.setNotificationBadge?.({ count, image }).catch(() => undefined);` ([link](https://github.com/goat-si/goat/blob/853902ddd3cbf2370408f801ddc64333a34db122/apps/web/src/threadNotifications.ts#L87)) — setNotificationBadge _(pinned 853902d)_
  - **raylee-ai/lancer** `apps/web/src/threadNotifications.ts`:80 — `void bridge?.setNotificationBadge({ count, image }).catch(() => undefined);` ([link](https://github.com/raylee-ai/lancer/blob/78307bfdaf80d776ebf17d32509fd63c18c730ba/apps/web/src/threadNotifications.ts#L80)) — setNotificationBadge _(pinned 78307bf)_
  - **LichAmnesia/openseek** `packages/gui/web/src/threadNotifications.ts`:82 — `void bridge?.setNotificationBadge({ count, image }).catch(() => undefined);` ([link](https://github.com/LichAmnesia/openseek/blob/c4c475d4e881083f9cc09ee7595807b22db54240/packages/gui/web/src/threadNotifications.ts#L82)) — setNotificationBadge _(pinned c4c475d)_
  - **phoiex/AAAAGENT** `t3-source/apps/web/src/threadNotifications.ts`:64 — `void bridge?.setNotificationBadge?.({ count, image }).catch(() => undefined);` ([link](https://github.com/phoiex/AAAAGENT/blob/2b8863d8f39e6e6fa57de61757528b982b5e870b/t3-source/apps/web/src/threadNotifications.ts#L64)) — setNotificationBadge _(pinned 2b8863d)_
  - **anton-abyzov/specwithcode** `apps/web/src/threadNotifications.ts`:99 — `void bridge?.setNotificationBadge?.({ count, image }).catch(() => undefined);` ([link](https://github.com/anton-abyzov/specwithcode/blob/f639e777fa1210970218712df5c8f50797028072/apps/web/src/threadNotifications.ts#L99)) — setNotificationBadge _(pinned f639e77)_

### q4 — Which T3 Code surfaces expose MCP servers and tools, HTML previews, scheduled tasks and external alerts?

- Status: **partial** (required)
- Supported:
  - **pingdotgg/t3code** `apps/web/src/components/settings/mcpServerForm.logic.ts`:76 — `oauth: Extract<McpServerTransport, { type: "http" }>["oauth"] | undefined,` ([link](https://github.com/pingdotgg/t3code/blob/9077b8374bb4c98568042239f2dec4fe78589396/apps/web/src/components/settings/mcpServerForm.logic.ts#L76)) — McpServerTransport _(pinned 9077b83)_
  - **1111mp/workrun-app** `apps/desktop/src/services/mcp-server.ts`:23 — `transport: McpServerTransport;` ([link](https://github.com/1111mp/workrun-app/blob/fad5d63e4723deb7c05ce6bfbca347d6a4ed413e/apps/desktop/src/services/mcp-server.ts#L23)) — McpServerTransport _(pinned fad5d63)_
  - **123Cx330Yrx/riftcoach-agent** `app/mcp/server.py`:1048 — `class McpServerTransport:` ([link](https://github.com/123Cx330Yrx/riftcoach-agent/blob/eb156d8bfd4cc062f5b56977141ba354b58e7f75/app/mcp/server.py#L1048)) — McpServerTransport _(pinned eb156d8)_
  - **233i/ore-code** `apps/desktop/src/services/mcpHost.ts`:28 — `export type McpServerTransport = "stdio" | "http";` ([link](https://github.com/233i/ore-code/blob/b36da0c05720cd033af68bdda75bb79acc5c5010/apps/desktop/src/services/mcpHost.ts#L28)) — McpServerTransport _(pinned b36da0c)_
  - **ayuayue/PiDeck** `src/shared/types/mcp.ts`:153 — `transport?: McpServerTransport;` ([link](https://github.com/ayuayue/PiDeck/blob/ae3c4b9949b6b17c09db52b851159f7c11e184c4/src/shared/types/mcp.ts#L153)) — McpServerTransport _(pinned ae3c4b9)_
  - **Backboard-io/Backboard-R-CLI** `src/core/mcp/config.ts`:46 — `export type McpServerTransport = "stdio" | "http";` ([link](https://github.com/Backboard-io/Backboard-R-CLI/blob/51bee17e02344de5fffd89523ce2b73d5042f216/src/core/mcp/config.ts#L46)) — McpServerTransport _(pinned 51bee17)_
  - **iyulab/memory-indexer** `tools/McpServer/McpServerTransport.cs`:8 — `public static class McpServerTransport` ([link](https://github.com/iyulab/memory-indexer/blob/e3bf694ff4d9563aeaac9acfa3adb519f7a51603/tools/McpServer/McpServerTransport.cs#L8)) — McpServerTransport _(pinned e3bf694)_
  - **knacklabs/gantry** `apps/core/src/domain/mcp/mcp-servers.ts`:48 — `transport: McpServerTransport;` ([link](https://github.com/knacklabs/gantry/blob/278b43695963aed057ad984fb92a76822eb79de2/apps/core/src/domain/mcp/mcp-servers.ts#L48)) — McpServerTransport _(pinned 278b436)_
  - **larksuite/lark-openapi-mcp** `src/mcp-server/shared/types.ts`:28 — `mode?: McpServerTransport;` ([link](https://github.com/larksuite/lark-openapi-mcp/blob/21920354ec6e3966b52e89152620c5085e496b55/src/mcp-server/shared/types.ts#L28)) — McpServerTransport _(pinned 2192035)_
  - **massmr/ewokbot** `src/mcp/server-config.ts`:6 — `readonly transport: McpServerTransport;` ([link](https://github.com/massmr/ewokbot/blob/d82e406e96bb3100af68258ddc568ee67557892a/src/mcp/server-config.ts#L6)) — McpServerTransport _(pinned d82e406)_
  - **mdennis281/dispatch** `packages/shared/src/mcp.ts`:73 — `transport?: McpServerTransport;` ([link](https://github.com/mdennis281/dispatch/blob/970f277cb9d96d1b9ed4647e6b8d9e6e0df15e2e/packages/shared/src/mcp.ts#L73)) — McpServerTransport _(pinned 970f277)_
  - **mirri-ai/mirricode** `packages/protocol/src/tool.ts`:24 — `export type McpServerTransport = z.infer<typeof mcpServerTransportSchema>;` ([link](https://github.com/mirri-ai/mirricode/blob/ce6231ddfad74a4fdbf43f79a0b7c5d522dbac98/packages/protocol/src/tool.ts#L24)) — McpServerTransport _(pinned ce6231d)_
  - **modelcontextprotocol-ce/go-sdk** `spec/transport.go`:75 — `GetTransport() (McpServerTransport, error)` ([link](https://github.com/modelcontextprotocol-ce/go-sdk/blob/0d9909e334f85715da75d39e66ecf27010b2db29/spec/transport.go#L75)) — McpServerTransport _(pinned 0d9909e)_
  - **opensourceops/agentctl** `src/mcp.ts`:342 — `constructor(private readonly servers: Record<string, McpServerTransport> = {}) {}` ([link](https://github.com/opensourceops/agentctl/blob/cde53704ca5363806d8f2d501c0e69c865fd4ee1/src/mcp.ts#L342)) — McpServerTransport _(pinned cde5370)_
  - **tddt/AgentFlyer** `src/mcp/types.ts`:117 — `transport: McpServerTransport;` ([link](https://github.com/tddt/AgentFlyer/blob/374cc0d14e6a3f34b06877431178315bbabe52b4/src/mcp/types.ts#L117)) — McpServerTransport _(pinned 374cc0d)_
  - **terion-labs/asura** `src/Asura.Core/McpServerTransport.cs`:59 — `public sealed record StreamableHttp : McpServerTransport` ([link](https://github.com/terion-labs/asura/blob/2c9e2853146572b1036ac44d33bb4775677c5661/src/Asura.Core/McpServerTransport.cs#L59)) — McpServerTransport _(pinned 2c9e285)_
  - **xjtu-wang/DigAgent** `src/digagent/mcp_models.py`:49 — `transport: McpServerTransport` ([link](https://github.com/xjtu-wang/DigAgent/blob/ed833bff74d338ed645e1c5e8a66d8a0bfb842e9/src/digagent/mcp_models.py#L49)) — McpServerTransport _(pinned ed833bf)_
  - **Yuyz0112/dewhale** `src/types.ts`:41 — `export type McpServerTransport =` ([link](https://github.com/Yuyz0112/dewhale/blob/2e11c0cd6ed3de2e5029a6d5fee320fefc8f3d51/src/types.ts#L41)) — McpServerTransport _(pinned 2e11c0c)_
  - **colzzky/AgenticMCP** `src/mcp/types.ts`:8 — `export type McpServerTransport = typeof StdioServerTransport;` ([link](https://github.com/colzzky/AgenticMCP/blob/23214d4c09075985d0e5bc10cd7e0655329ebd1e/src/mcp/types.ts#L8)) — McpServerTransport _(pinned 23214d4)_
  - **bluethenics/adcode** `apps/server/src/mcp/McpToolExposure.ts`:93 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query, options) {` ([link](https://github.com/bluethenics/adcode/blob/e1f056ccd183d8ba2ee9b6390f7d369adf260882/apps/server/src/mcp/McpToolExposure.ts#L93)) — McpToolExposure _(pinned e1f056c)_
  - **krl-gr/upcomputer** `apps/server/src/mcp/McpToolExposure.ts`:137 — `>()("t3/mcp/McpToolExposure") {}` ([link](https://github.com/krl-gr/upcomputer/blob/9647e64ba95986efb93500b56e16c2f3509eaf5a/apps/server/src/mcp/McpToolExposure.ts#L137)) — McpToolExposure _(pinned 9647e64)_
  - **orq-ai/orq-node** `src/models/components/mcptoolexposure.ts`:90 — `'Failed to parse 'McpToolExposure' from JSON',` ([link](https://github.com/orq-ai/orq-node/blob/357faa6380123890b5443869c1c46e01c9fb5779/src/models/components/mcptoolexposure.ts#L90)) — McpToolExposure _(pinned 357faa6)_
  - **orq-ai/orq-python** `src/orq_ai_sdk/models/mcptoolexposure.py`:27 — `class McpToolExposure(BaseModel):` ([link](https://github.com/orq-ai/orq-python/blob/f446c2ab1cd3a66daa9a5c86c3a9d4ca39551b87/src/orq_ai_sdk/models/mcptoolexposure.py#L27)) — McpToolExposure _(pinned f446c2a)_
  - **0xsline/OpenChatCut** `server/external-agent/mcp-tool-exposure.ts`:108 — `exposure: McpToolExposure,` ([link](https://github.com/0xsline/OpenChatCut/blob/1d555c2b0684fd765a97652e5ce59989cb8cfed2/server/external-agent/mcp-tool-exposure.ts#L108)) — McpToolExposure _(pinned 1d555c2)_
  - **AnnaSuSu/Cadro** `apps/server/src/mcp/McpToolExposure.ts`:63 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query) {` ([link](https://github.com/AnnaSuSu/Cadro/blob/78bce193c8285984f97f58ddcf74a9593bb8cf3e/apps/server/src/mcp/McpToolExposure.ts#L63)) — McpToolExposure _(pinned 78bce19)_
  - **caopulan/Bottega** `apps/server/src/mcp/McpToolExposure.ts`:63 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query) {` ([link](https://github.com/caopulan/Bottega/blob/5d5a388467822cefd2ae10c26ab572b74feb2944/apps/server/src/mcp/McpToolExposure.ts#L63)) — McpToolExposure _(pinned 5d5a388)_
  - **deathemperor/infinitus** `apps/server/src/mcp/McpToolExposure.ts`:93 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query, options) {` ([link](https://github.com/deathemperor/infinitus/blob/65277f40986d7ece4f5b3aef31eda78e654462a9/apps/server/src/mcp/McpToolExposure.ts#L93)) — McpToolExposure _(pinned 65277f4)_
  - **dimaggi-ai/d4research** `apps/server/src/mcp/McpToolExposure.ts`:93 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query, options) {` ([link](https://github.com/dimaggi-ai/d4research/blob/cdab63b4c10c430157fa9c8e53aae92c0854981d/apps/server/src/mcp/McpToolExposure.ts#L93)) — McpToolExposure _(pinned cdab63b)_
  - **edgyarmati/gedcode** `apps/server/src/mcp/McpToolExposure.ts`:93 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query, options) {` ([link](https://github.com/edgyarmati/gedcode/blob/96b88963821118963dc9fc9a0c142a8755756609/apps/server/src/mcp/McpToolExposure.ts#L93)) — McpToolExposure _(pinned 96b8896)_
  - **feelmypain/zerocode** `apps/server/src/mcp/McpToolExposure.ts`:63 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query) {` ([link](https://github.com/feelmypain/zerocode/blob/db619ba2099d3211397de1873319a3433659ce4d/apps/server/src/mcp/McpToolExposure.ts#L63)) — McpToolExposure _(pinned db619ba)_
  - **ferax564/OrbiWork** `apps/server/src/mcp/McpToolExposure.ts`:63 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query) {` ([link](https://github.com/ferax564/OrbiWork/blob/d274586bbbf500972050d6dc769fd2e7f32bbcc1/apps/server/src/mcp/McpToolExposure.ts#L63)) — McpToolExposure _(pinned d274586)_
  - **NateWeav/t3code-hermes** `apps/server/src/mcp/McpToolExposure.ts`:93 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query, options) {` ([link](https://github.com/NateWeav/t3code-hermes/blob/183641842f07cd75115d4943cf91a53c43dd430b/apps/server/src/mcp/McpToolExposure.ts#L93)) — McpToolExposure _(pinned 1836418)_
  - **pangramlabs/t3code-project-hub** `apps/server/src/mcp/McpToolExposure.ts`:147 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query, options) {` ([link](https://github.com/pangramlabs/t3code-project-hub/blob/af7631818f503ba72783a1036c86bb4b05ba18b0/apps/server/src/mcp/McpToolExposure.ts#L147)) — McpToolExposure _(pinned af76318)_
  - **RudyCity/superagent** `src/core/mcp/mcpToolExposure.ts`:41 — `export function saveMcpToolExposure(mode: McpToolExposure): void {` ([link](https://github.com/RudyCity/superagent/blob/b8b5800c1b93c89e09191aecaf8094aba78205bf/src/core/mcp/mcpToolExposure.ts#L41)) — McpToolExposure _(pinned b8b5800)_
  - **Saikrishna-Ambeti/kairo** `apps/server/src/mcp/McpToolExposure.ts`:63 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query) {` ([link](https://github.com/Saikrishna-Ambeti/kairo/blob/f2cfca16fcabcbb7b68912d871e1926daa2f9344/apps/server/src/mcp/McpToolExposure.ts#L63)) — McpToolExposure _(pinned f2cfca1)_
  - **shxuryaaz/poseidon** `apps/server/src/mcp/McpToolExposure.ts`:63 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query) {` ([link](https://github.com/shxuryaaz/poseidon/blob/a8fe15412ba76b9dc198899d29e908b4d7a933f4/apps/server/src/mcp/McpToolExposure.ts#L63)) — McpToolExposure _(pinned a8fe154)_
  - **supabitapp/supaterm** `apps/server/src/mcp/McpToolExposure.ts`:93 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query, options) {` ([link](https://github.com/supabitapp/supaterm/blob/6b97ce1f9cc51f7869326d50aff68afb65e9dd4c/apps/server/src/mcp/McpToolExposure.ts#L93)) — McpToolExposure _(pinned 6b97ce1)_
  - **sylin-org/koan-framework** `src/Koan.Mcp/Initialization/McpToolExposure.cs`:15 — `internal static class McpToolExposure` ([link](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Initialization/McpToolExposure.cs#L15)) — McpToolExposure _(pinned c7dd101)_
  - **useLexora/Lexora** `apps/buddy/shared/connectors/mcpToolExposure.ts`:2 — `export type McpToolExposure = typeof MCP_TOOL_EXPOSURES[number]` ([link](https://github.com/useLexora/Lexora/blob/b7297ae586ffb568cc4831598279c272ef3f46e4/apps/buddy/shared/connectors/mcpToolExposure.ts#L2)) — McpToolExposure _(pinned b7297ae)_
  - **Willen131/Co-op-Code** `apps/server/src/mcp/McpToolExposure.ts`:65 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query) {` ([link](https://github.com/Willen131/Co-op-Code/blob/f98e785771a1f3a5337425ae47cfdf9b27d09ab3/apps/server/src/mcp/McpToolExposure.ts#L65)) — McpToolExposure _(pinned f98e785)_
  - **ZelinZhu-Richard/z9code** `apps/server/src/mcp/McpToolExposure.ts`:63 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query) {` ([link](https://github.com/ZelinZhu-Richard/z9code/blob/6fcdd6fc697f34661e804e1aa9e9bb28501da3e6/apps/server/src/mcp/McpToolExposure.ts#L63)) — McpToolExposure _(pinned 6fcdd6f)_
  - **zhenyu-cpu/z3code** `apps/server/src/mcp/McpToolExposure.ts`:93 — `search: Effect.fn("McpToolExposure.search")(function* (providerSessionId, query, options) {` ([link](https://github.com/zhenyu-cpu/z3code/blob/7b81cc5e281148c5869f6fa8a01784fbe4b26010/apps/server/src/mcp/McpToolExposure.ts#L93)) — McpToolExposure _(pinned 7b81cc5)_
  - **pingdotgg/t3code** `apps/server/src/mcp/toolkits/html/tools.ts`:77 — `const HtmlRenderTool = Tool.make(HTML_RENDER_TOOL_NAME, {` ([link](https://github.com/pingdotgg/t3code/blob/9077b8374bb4c98568042239f2dec4fe78589396/apps/server/src/mcp/toolkits/html/tools.ts#L77)) — HTML_RENDER_TOOL_NAME _(pinned 9077b83)_
  - **krl-gr/upcomputer** `apps/server/src/mcp/toolkits/html/tools.ts`:79 — `const HtmlRenderTool = Tool.make(HTML_RENDER_TOOL_NAME, {` ([link](https://github.com/krl-gr/upcomputer/blob/9647e64ba95986efb93500b56e16c2f3509eaf5a/apps/server/src/mcp/toolkits/html/tools.ts#L79)) — HTML_RENDER_TOOL_NAME _(pinned 9647e64)_
  - **raylee-ai/lancer** `apps/server/src/mcp/toolkits/html/tools.ts`:78 — `const HtmlRenderTool = Tool.make(HTML_RENDER_TOOL_NAME, {` ([link](https://github.com/raylee-ai/lancer/blob/78307bfdaf80d776ebf17d32509fd63c18c730ba/apps/server/src/mcp/toolkits/html/tools.ts#L78)) — HTML_RENDER_TOOL_NAME _(pinned 78307bf)_
  - **pingdotgg/t3code** `apps/server/src/scheduledTasks/ScheduledTaskService.ts`:1774 — `"ScheduledTaskService.upsert",` ([link](https://github.com/pingdotgg/t3code/blob/9077b8374bb4c98568042239f2dec4fe78589396/apps/server/src/scheduledTasks/ScheduledTaskService.ts#L1774)) — ScheduledTaskService _(pinned 9077b83)_
- Leads (not proof):
  - pingdotgg/t3code `apps/server/src/mcp/McpHttpServer.ts` — McpToolExposure: The source mentions a required signal only on import, use, require, or re-export lines; that is a lead, not evidence of implementation.
  - goat-si/goat `packages/shared/src/toolOutput.ts` — HTML_RENDER_TOOL_NAME: The source mentions a required signal only on import, use, require, or re-export lines; that is a lead, not evidence of implementation.
  - LichAmnesia/openseek `packages/gui-server/src/mcp/toolkits/html.ts` — HTML_RENDER_TOOL_NAME: The source mentions a required signal only on import, use, require, or re-export lines; that is a lead, not evidence of implementation.
- Unsatisfied facts: McpServerTransport; McpToolExposure; HTML_RENDER_TOOL_NAME; ScheduledTaskService
- Next reads (unopened search hits):
  - `ThinkInAIXYZ/deepchat:src/shared/agentTools.ts`
  - `ThinkInAIXYZ/deepchat:src/main/agent/dim/htmlRender.ts`
  - `ThinkInAIXYZ/deepchat:src/shared/agentHtmlRenderTool.ts`
  - `ThinkInAIXYZ/deepchat:src/main/tool/agentTools/agentHtmlRenderTool.ts`
  - `ThinkInAIXYZ/deepchat:src/main/session/data/tables/deepchatAssistantBlocks.ts`
  - `ThinkInAIXYZ/deepchat:src/main/tool/agentTools/agentToolManager.ts`

### q5 — How does CLIProxyAPI expose quota readings or threshold alerts to clients?

- Status: **satisfied** (optional)
- Supported:
  - **router-for-me/CLIProxyAPI** `internal/api/handlers/management/plugin_quota.go`:61 — `func (h *Handler) FetchCredentialQuota(c *gin.Context) {` ([link](https://github.com/router-for-me/CLIProxyAPI/blob/8aaf875c8dddf577d47f57b01206bdffa255ddbb/internal/api/handlers/management/plugin_quota.go#L61)) — FetchCredentialQuota _(pinned 8aaf875)_
  - **router-for-me/CLIProxyAPIHome** `internal/cluster/management/quota_v8.go`:63 — `func (h *Handler) FetchCredentialQuota(c *gin.Context) {` ([link](https://github.com/router-for-me/CLIProxyAPIHome/blob/c82206072961f5ccebb4c7e09f6e2e21968f5864/internal/cluster/management/quota_v8.go#L63)) — FetchCredentialQuota _(pinned c822060)_
  - **265866/taproot** `internal/api/handlers/management/plugin_quota.go`:61 — `func (h *Handler) FetchCredentialQuota(c *gin.Context) {` ([link](https://github.com/265866/taproot/blob/68d53c8488bcb81d69b051f2b103a127834eb22e/internal/api/handlers/management/plugin_quota.go#L61)) — FetchCredentialQuota _(pinned 68d53c8)_
  - **6c696e68/CLIProxyAPI-keyrelay** `internal/api/handlers/management/plugin_quota.go`:61 — `func (h *Handler) FetchCredentialQuota(c *gin.Context) {` ([link](https://github.com/6c696e68/CLIProxyAPI-keyrelay/blob/f0af2f5feefd1385a1be6eda29c63a12dad2e150/internal/api/handlers/management/plugin_quota.go#L61)) — FetchCredentialQuota _(pinned f0af2f5)_
  - **aikins01/CLIProxyAPI** `internal/api/handlers/management/plugin_quota.go`:58 — `func (h *Handler) FetchCredentialQuota(c *gin.Context) {` ([link](https://github.com/aikins01/CLIProxyAPI/blob/ac02da6c05e18f465aa7e3ed5b0a65a2f060917d/internal/api/handlers/management/plugin_quota.go#L58)) — FetchCredentialQuota _(pinned ac02da6)_
  - **ANG-Ventures/CLIProxyAPI** `internal/api/handlers/management/plugin_quota.go`:59 — `func (h *Handler) FetchCredentialQuota(c *gin.Context) {` ([link](https://github.com/ANG-Ventures/CLIProxyAPI/blob/4a2c81864f31f39308e946c4c65e72147855da6e/internal/api/handlers/management/plugin_quota.go#L59)) — FetchCredentialQuota _(pinned 4a2c818)_

## What was searched

| Question | Compiled query | Endpoint | Outcome | Results |
|---|---|---|---|---:|
| Which manifest events drive pane labels, and which manifest actions open popups or deliver alerts in public Herdr plugins? | `pane-index.py` | codeSearch | succeeded (relevant_leads) | 1 |
| How does upstream Herdr load plugin event hooks, select the IPC socket, resolve sidebar tokens and render notifications? | `RawPluginManifestEventHook` | codeSearch | succeeded (relevant_leads) | 48 |
| How does pingdotgg/t3code fetch, configure and render provider usage limits and deliver desktop alerts? | `usageLimitSources` | codeSearch | succeeded (relevant_leads) | 25 |
| Which T3 Code surfaces expose MCP servers and tools, HTML previews, scheduled tasks and external alerts? | `McpServerTransport` | codeSearch | succeeded (relevant_leads) | 25 |
| How does CLIProxyAPI expose quota readings or threshold alerts to clients? | `FetchCredentialQuota` | codeSearch | succeeded (relevant_leads) | 26 |
| Which manifest events drive pane labels, and which manifest actions open popups or deliver alerts in public Herdr plugins? | `pane-index.py derive_label herdr-palette` | codeSearch | succeeded (empty) | 0 |
| Which manifest events drive pane labels, and which manifest actions open popups or deliver alerts in public Herdr plugins? | `derive_label` | codeSearch | succeeded (relevant_leads) | 28 |
| Which manifest events drive pane labels, and which manifest actions open popups or deliver alerts in public Herdr plugins? | `herdr-palette` | codeSearch | succeeded (relevant_leads) | 27 |
| How does pingdotgg/t3code fetch, configure and render provider usage limits and deliver desktop alerts? | `usageLimitSources UsageLimitsSection setNotificationBadge` | codeSearch | succeeded (empty) | 0 |
| Which T3 Code surfaces expose MCP servers and tools, HTML previews, scheduled tasks and external alerts? | `McpServerTransport McpToolExposure HTML_RENDER_TOOL_NAME ScheduledTaskService` | codeSearch | succeeded (empty) | 0 |
| How does pingdotgg/t3code fetch, configure and render provider usage limits and deliver desktop alerts? | `UsageLimitsSection` | codeSearch | succeeded (relevant_leads) | 25 |
| How does pingdotgg/t3code fetch, configure and render provider usage limits and deliver desktop alerts? | `setNotificationBadge` | codeSearch | succeeded (relevant_leads) | 25 |
| Which T3 Code surfaces expose MCP servers and tools, HTML previews, scheduled tasks and external alerts? | `McpToolExposure` | codeSearch | succeeded (relevant_leads) | 25 |
| Which T3 Code surfaces expose MCP servers and tools, HTML previews, scheduled tasks and external alerts? | `HTML_RENDER_TOOL_NAME` | codeSearch | succeeded (relevant_leads) | 45 |
| Which T3 Code surfaces expose MCP servers and tools, HTML previews, scheduled tasks and external alerts? | `ScheduledTaskService` | codeSearch | succeeded (relevant_leads) | 32 |
| How does upstream Herdr load plugin event hooks, select the IPC socket, resolve sidebar tokens and render notifications? | `RawPluginManifestEventHook derive_client_socket_from_api_socket SidebarTokenStyle render_visible_notification` | codeSearch | succeeded (empty) | 0 |
| How does upstream Herdr load plugin event hooks, select the IPC socket, resolve sidebar tokens and render notifications? | `SidebarTokenStyle` | codeSearch | succeeded (relevant_leads) | 43 |
| How does upstream Herdr load plugin event hooks, select the IPC socket, resolve sidebar tokens and render notifications? | `derive_client_socket_from_api_socket` | codeSearch | succeeded (relevant_leads) | 25 |
| How does upstream Herdr load plugin event hooks, select the IPC socket, resolve sidebar tokens and render notifications? | `render_visible_notification` | codeSearch | succeeded (relevant_leads) | 24 |

## Candidates

| Repository | Files read | Unavailable | Supported claims | State |
|---|---:|---:|---:|---|
| [pingdotgg/t3code](https://github.com/pingdotgg/t3code) | 31 | 0 | 6 | ineligible |
| [krl-gr/upcomputer](https://github.com/krl-gr/upcomputer) | 21 | 0 | 4 | ineligible |
| [flockr-sh/flockr](https://github.com/flockr-sh/flockr) | 11 | 0 | 4 | ineligible |
| [herdrdev/herdr](https://github.com/herdrdev/herdr) | 10 | 0 | 4 | ineligible |
| [anton-abyzov/specwithcode](https://github.com/anton-abyzov/specwithcode) | 8 | 0 | 3 | ineligible |
| [dzevs/zynk](https://github.com/dzevs/zynk) | 7 | 0 | 3 | ineligible |
| [Acture/teaser](https://github.com/Acture/teaser) | 6 | 0 | 3 | ineligible |
| [Allternit/allternit-platform](https://github.com/Allternit/allternit-platform) | 6 | 0 | 3 | ineligible |
| [bluethenics/adcode](https://github.com/bluethenics/adcode) | 7 | 0 | 2 | ineligible |
| [raylee-ai/lancer](https://github.com/raylee-ai/lancer) | 6 | 0 | 2 | ineligible |
| [phoiex/AAAAGENT](https://github.com/phoiex/AAAAGENT) | 5 | 0 | 2 | ineligible |
| [aj-omanai/1st](https://github.com/aj-omanai/1st) | 4 | 0 | 2 | ineligible |
| [caelum0x/recoder.xyz](https://github.com/caelum0x/recoder.xyz) | 4 | 0 | 2 | ineligible |
| [shunia/herdr-pane-index](https://github.com/shunia/herdr-pane-index) | 3 | 0 | 2 | ineligible |
| [goat-si/goat](https://github.com/goat-si/goat) | 8 | 0 | 1 | ineligible |
| [vjeantet/herdr-palette](https://github.com/vjeantet/herdr-palette) | 6 | 0 | 1 | ineligible |
| [amywork777/studio](https://github.com/amywork777/studio) | 5 | 0 | 1 | ineligible |
| [rapidpro/rapidpro](https://github.com/rapidpro/rapidpro) | 4 | 0 | 1 | ineligible |
| [LichAmnesia/openseek](https://github.com/LichAmnesia/openseek) | 3 | 0 | 1 | ineligible |
| [alivecontext/alive](https://github.com/alivecontext/alive) | 3 | 0 | 1 | ineligible |
| [opensourceops/agentctl](https://github.com/opensourceops/agentctl) | 3 | 0 | 1 | ineligible |
| [router-for-me/CLIProxyAPI](https://github.com/router-for-me/CLIProxyAPI) | 2 | 0 | 1 | ineligible |
| [router-for-me/CLIProxyAPIHome](https://github.com/router-for-me/CLIProxyAPIHome) | 2 | 0 | 1 | ineligible |
| [123Cx330Yrx/riftcoach-agent](https://github.com/123Cx330Yrx/riftcoach-agent) | 2 | 0 | 1 | ineligible |
| [233i/ore-code](https://github.com/233i/ore-code) | 2 | 0 | 1 | ineligible |
| [0x7067/claude-jev](https://github.com/0x7067/claude-jev) | 2 | 0 | 1 | ineligible |
| [Backboard-io/Backboard-R-CLI](https://github.com/Backboard-io/Backboard-R-CLI) | 2 | 0 | 1 | ineligible |
| [orq-ai/orq-node](https://github.com/orq-ai/orq-node) | 2 | 0 | 1 | ineligible |
| [orq-ai/orq-python](https://github.com/orq-ai/orq-python) | 2 | 0 | 1 | ineligible |
| [1111mp/workrun-app](https://github.com/1111mp/workrun-app) | 1 | 0 | 1 | ineligible |
| [Absterrg0/circe](https://github.com/Absterrg0/circe) | 1 | 0 | 1 | ineligible |
| [265866/taproot](https://github.com/265866/taproot) | 1 | 0 | 1 | ineligible |
| [Absterrg0/Kurambit](https://github.com/Absterrg0/Kurambit) | 1 | 0 | 1 | ineligible |
| [6c696e68/CLIProxyAPI-keyrelay](https://github.com/6c696e68/CLIProxyAPI-keyrelay) | 1 | 0 | 1 | ineligible |
| [ayuayue/PiDeck](https://github.com/ayuayue/PiDeck) | 1 | 0 | 1 | ineligible |
| [aikins01/CLIProxyAPI](https://github.com/aikins01/CLIProxyAPI) | 1 | 0 | 1 | ineligible |
| [ANG-Ventures/CLIProxyAPI](https://github.com/ANG-Ventures/CLIProxyAPI) | 1 | 0 | 1 | ineligible |
| [ashakirzianov/t3code-extensible-bach](https://github.com/ashakirzianov/t3code-extensible-bach) | 1 | 0 | 1 | ineligible |
| [iyulab/memory-indexer](https://github.com/iyulab/memory-indexer) | 1 | 0 | 1 | ineligible |
| [knacklabs/gantry](https://github.com/knacklabs/gantry) | 1 | 0 | 1 | ineligible |
| [larksuite/lark-openapi-mcp](https://github.com/larksuite/lark-openapi-mcp) | 1 | 0 | 1 | ineligible |
| [massmr/ewokbot](https://github.com/massmr/ewokbot) | 1 | 0 | 1 | ineligible |
| [mdennis281/dispatch](https://github.com/mdennis281/dispatch) | 1 | 0 | 1 | ineligible |
| [mirri-ai/mirricode](https://github.com/mirri-ai/mirricode) | 1 | 0 | 1 | ineligible |
| [modelcontextprotocol-ce/go-sdk](https://github.com/modelcontextprotocol-ce/go-sdk) | 1 | 0 | 1 | ineligible |
| [tddt/AgentFlyer](https://github.com/tddt/AgentFlyer) | 1 | 0 | 1 | ineligible |
| [terion-labs/asura](https://github.com/terion-labs/asura) | 1 | 0 | 1 | ineligible |
| [xjtu-wang/DigAgent](https://github.com/xjtu-wang/DigAgent) | 1 | 0 | 1 | ineligible |
| [Yuyz0112/dewhale](https://github.com/Yuyz0112/dewhale) | 1 | 0 | 1 | ineligible |
| [colzzky/AgenticMCP](https://github.com/colzzky/AgenticMCP) | 1 | 0 | 1 | ineligible |
| [0xsline/OpenChatCut](https://github.com/0xsline/OpenChatCut) | 1 | 0 | 1 | ineligible |
| [AnnaSuSu/Cadro](https://github.com/AnnaSuSu/Cadro) | 1 | 0 | 1 | ineligible |
| [caopulan/Bottega](https://github.com/caopulan/Bottega) | 1 | 0 | 1 | ineligible |
| [deathemperor/infinitus](https://github.com/deathemperor/infinitus) | 1 | 0 | 1 | ineligible |
| [dimaggi-ai/d4research](https://github.com/dimaggi-ai/d4research) | 1 | 0 | 1 | ineligible |
| [edgyarmati/gedcode](https://github.com/edgyarmati/gedcode) | 1 | 0 | 1 | ineligible |
| [feelmypain/zerocode](https://github.com/feelmypain/zerocode) | 1 | 0 | 1 | ineligible |
| [ferax564/OrbiWork](https://github.com/ferax564/OrbiWork) | 1 | 0 | 1 | ineligible |
| [NateWeav/t3code-hermes](https://github.com/NateWeav/t3code-hermes) | 1 | 0 | 1 | ineligible |
| [pangramlabs/t3code-project-hub](https://github.com/pangramlabs/t3code-project-hub) | 1 | 0 | 1 | ineligible |
| [RudyCity/superagent](https://github.com/RudyCity/superagent) | 1 | 0 | 1 | ineligible |
| [Saikrishna-Ambeti/kairo](https://github.com/Saikrishna-Ambeti/kairo) | 1 | 0 | 1 | ineligible |
| [shxuryaaz/poseidon](https://github.com/shxuryaaz/poseidon) | 1 | 0 | 1 | ineligible |
| [supabitapp/supaterm](https://github.com/supabitapp/supaterm) | 1 | 0 | 1 | ineligible |
| [sylin-org/koan-framework](https://github.com/sylin-org/koan-framework) | 1 | 0 | 1 | ineligible |
| [useLexora/Lexora](https://github.com/useLexora/Lexora) | 1 | 0 | 1 | ineligible |
| [Willen131/Co-op-Code](https://github.com/Willen131/Co-op-Code) | 1 | 0 | 1 | ineligible |
| [ZelinZhu-Richard/z9code](https://github.com/ZelinZhu-Richard/z9code) | 1 | 0 | 1 | ineligible |
| [zhenyu-cpu/z3code](https://github.com/zhenyu-cpu/z3code) | 1 | 0 | 1 | ineligible |
| [timmaffett/herdr_plugin_survey](https://github.com/timmaffett/herdr_plugin_survey) | 4 | 1 | 0 | ineligible |
| [mourix/VCThunder](https://github.com/mourix/VCThunder) | 4 | 0 | 0 | ineligible |
| [beardedparrott/Orchicon](https://github.com/beardedparrott/Orchicon) | 3 | 0 | 0 | ineligible |
| [ktvdung2812/TProxy](https://github.com/ktvdung2812/TProxy) | 2 | 0 | 0 | ineligible |
| [team-alembic/flicker](https://github.com/team-alembic/flicker) | 1 | 0 | 0 | ineligible |
| [BlinkZer0/Phys-MCP](https://github.com/BlinkZer0/Phys-MCP) | 1 | 0 | 0 | ineligible |
| [hecatehq/hecate](https://github.com/hecatehq/hecate) | 1 | 0 | 0 | ineligible |
| [HuXiangyu123/Research_Workflow_Agent](https://github.com/HuXiangyu123/Research_Workflow_Agent) | 1 | 0 | 0 | ineligible |
| [ricky-theseus/DaisyCode](https://github.com/ricky-theseus/DaisyCode) | 1 | 0 | 0 | ineligible |
| [shenjingnan/xiaozhi-client](https://github.com/shenjingnan/xiaozhi-client) | 1 | 0 | 0 | ineligible |
| [veloper/mcpzoo](https://github.com/veloper/mcpzoo) | 1 | 0 | 0 | ineligible |

## Budget receipt

- Searches 19/32; file reads 143/150; RPC calls 322; unbudgeted metadata calls 160; elapsed 224s.

## Diagnostics

8 warning(s): reinvested budget (6), source reference (1), missingProof (1).

- source reference: timmaffett/herdr_plugin_survey:llm_memory/skills/session-workspace-management.md (obs_timmaffett_herdr_plugin_survey_1) references scripts/auto_name.py`. (python3 scripts/auto_name.py`.); scheduled within the file-read budget.
- missingProof: timmaffett/herdr_plugin_survey:scripts/auto_name.py`. read failed (Octocode tool "ghGetFileContent" failed : {"results":[],"errors":[{"id":"timmaffett/herdr_plugin_survey:scripts/auto_name.py`.","owner":"timmaffett","repo":"herdr_plugin_survey","path":"scripts/auto_name.py`.","error":"Repository, resource, or path not found (HTTP 404) — verify the path (exact case, no leading slash) and the branch (a bad ref also 404s); list the tree with ghViewRepoStructure(owner:\"timmaffett\", repo:\"herdr_plugin_survey\")"}]}).
- reinvested budget: round 1 read 8 unread search hit(s) for unresolved question(s) q4.
- reinvested budget: round 2 read 10 unread search hit(s) for unresolved question(s) q4.
- reinvested budget: round 3 read 8 unread search hit(s) for unresolved question(s) q4.
- reinvested budget: round 4 read 8 unread search hit(s) for unresolved question(s) q4.
- reinvested budget: round 5 read 8 unread search hit(s) for unresolved question(s) q4.
- reinvested budget: round 6 read 2 unread search hit(s) for unresolved question(s) q4.

## Skeptic notes

- A supported finding is a quotation, not verified behavior: open the file at the cited revision and read the surrounding control flow.
- Leads state the signals in files this fact cannot count (documentation, changelogs, imports); they point at where to look, not at proof.
- Unsatisfied facts with unopened hits are the cheapest next step: resume the run or read those files directly.
