# Implementation Checklist: Choose source-backed display and alert integration points for tokenmaxx in Herdr and T3 Code

> Run status: **partial** (Required questions remain unsatisfied.). Quotations confirm text at a cited path; they do not verify runtime behavior.

## Verify evidence at source

- [ ] shunia/herdr-pane-index `herdr-plugin.toml:87` — pane-index.py @ 49dd2a9
- [ ] shunia/herdr-pane-index `pane-index.py:451` — derive_label @ 49dd2a9
- [ ] rapidpro/rapidpro `temba/msgs/views.py:784` — derive_label @ c9ded54
- [ ] 0x7067/claude-jev `scripts/observed.py:261` — derive_label @ 3eb26b8
- [ ] alivecontext/alive `plugins/alive/skills/demo/lib.py:44` — derive_label @ 1b57e14
- [ ] vjeantet/herdr-palette `scripts/fetch-or-build.sh:169` — herdr-palette @ dd39f0e
- [ ] herdrdev/herdr `src/app/api/plugins/manifest.rs:29` — RawPluginManifestEventHook @ fc0f99a
- [ ] Acture/teaser `src/runtime/herdr/src/app/api/plugins/manifest.rs:29` — RawPluginManifestEventHook @ 5062d10
- [ ] aj-omanai/1st `herdr/src/app/api/plugins/manifest.rs:29` — RawPluginManifestEventHook @ 6eea489
- [ ] Allternit/allternit-platform `factory/pane/src/app/api/plugins/manifest.rs:29` — RawPluginManifestEventHook @ ada09bb
- [ ] caelum0x/recoder.xyz `apps/desktop/engines/loom/src/app/api/plugins/manifest.rs:29` — RawPluginManifestEventHook @ 1abf63b
- [ ] dzevs/zynk `src/app/api/plugins/manifest.rs:31` — RawPluginManifestEventHook @ 590c0f8
- [ ] flockr-sh/flockr `src/app/api/plugins/manifest.rs:31` — RawPluginManifestEventHook @ 835d96b
- [ ] herdrdev/herdr `src/server/socket_paths.rs:115` — derive_client_socket_from_api_socket @ fc0f99a
- [ ] Acture/teaser `src/runtime/herdr/src/server/socket_paths.rs:115` — derive_client_socket_from_api_socket @ 5062d10
- [ ] aj-omanai/1st `herdr/src/server/socket_paths.rs:123` — derive_client_socket_from_api_socket @ 6eea489
- [ ] Allternit/allternit-platform `factory/pane/src/server/socket_paths.rs:115` — derive_client_socket_from_api_socket @ ada09bb
- [ ] caelum0x/recoder.xyz `apps/desktop/engines/loom/src/server/socket_paths.rs:115` — derive_client_socket_from_api_socket @ 1abf63b
- [ ] dzevs/zynk `src/server/socket_paths.rs:129` — derive_client_socket_from_api_socket @ 590c0f8
- [ ] flockr-sh/flockr `src/server/socket_paths.rs:115` — derive_client_socket_from_api_socket @ 835d96b
- [ ] herdrdev/herdr `src/config.rs:32` — SidebarTokenStyle @ fc0f99a
- [ ] dzevs/zynk `src/config/sidebar.rs:148` — SidebarTokenStyle @ 590c0f8
- [ ] flockr-sh/flockr `src/config/sidebar.rs:169` — SidebarTokenStyle @ 835d96b
- [ ] herdrdev/herdr `src/client/shell/notifications.rs:180` — render_visible_notification @ fc0f99a
- [ ] Acture/teaser `src/runtime/herdr/src/client/shell/notifications.rs:180` — render_visible_notification @ 5062d10
- [ ] Allternit/allternit-platform `factory/pane/src/client/shell/notifications.rs:180` — render_visible_notification @ ada09bb
- [ ] flockr-sh/flockr `src/client/shell/notifications.rs:180` — render_visible_notification @ 835d96b
- [ ] pingdotgg/t3code `apps/web/src/components/usage/UsageLimits.tsx:424` — usageLimitSources @ 9077b83
- [ ] bluethenics/adcode `apps/server/src/usage/UsageLimitSources.ts:189` — usageLimitSources @ e1f056c
- [ ] krl-gr/upcomputer `apps/server/src/usage/UsageLimitSources.ts:269` — usageLimitSources @ 9647e64
- [ ] phoiex/AAAAGENT `t3-source/apps/server/src/usage/UsageLimitSources.ts:185` — usageLimitSources @ 2b8863d
- [ ] Absterrg0/circe `apps/server/src/usage/UsageLimitSources.ts:185` — usageLimitSources @ fa33fa1
- [ ] Absterrg0/Kurambit `apps/server/src/usage/UsageLimitSources.ts:169` — usageLimitSources @ 703f97c
- [ ] amywork777/studio `apps/server/src/usage/UsageLimitSources.ts:202` — usageLimitSources @ f277812
- [ ] anton-abyzov/specwithcode `apps/server/src/usage/UsageLimitSources.ts:176` — usageLimitSources @ f639e77
- [ ] ashakirzianov/t3code-extensible-bach `apps/server/src/usage/UsageLimitSources.ts:190` — usageLimitSources @ fad39b9
- [ ] pingdotgg/t3code `apps/web/src/components/usage/UsageLimits.tsx:397` — UsageLimitsSection @ 9077b83
- [ ] anton-abyzov/specwithcode `apps/web/src/components/usage/UsageLimitsSection.tsx:41` — UsageLimitsSection @ f639e77
- [ ] pingdotgg/t3code `apps/web/src/threadNotifications.ts:81` — setNotificationBadge @ 9077b83
- [ ] krl-gr/upcomputer `apps/web/src/threadNotifications.ts:81` — setNotificationBadge @ 9647e64
- [ ] goat-si/goat `apps/web/src/threadNotifications.ts:87` — setNotificationBadge @ 853902d
- [ ] raylee-ai/lancer `apps/web/src/threadNotifications.ts:80` — setNotificationBadge @ 78307bf
- [ ] LichAmnesia/openseek `packages/gui/web/src/threadNotifications.ts:82` — setNotificationBadge @ c4c475d
- [ ] phoiex/AAAAGENT `t3-source/apps/web/src/threadNotifications.ts:64` — setNotificationBadge @ 2b8863d
- [ ] anton-abyzov/specwithcode `apps/web/src/threadNotifications.ts:99` — setNotificationBadge @ f639e77
- [ ] pingdotgg/t3code `apps/web/src/components/settings/mcpServerForm.logic.ts:76` — McpServerTransport @ 9077b83
- [ ] 1111mp/workrun-app `apps/desktop/src/services/mcp-server.ts:23` — McpServerTransport @ fad5d63
- [ ] 123Cx330Yrx/riftcoach-agent `app/mcp/server.py:1048` — McpServerTransport @ eb156d8
- [ ] 233i/ore-code `apps/desktop/src/services/mcpHost.ts:28` — McpServerTransport @ b36da0c
- [ ] ayuayue/PiDeck `src/shared/types/mcp.ts:153` — McpServerTransport @ ae3c4b9
- [ ] Backboard-io/Backboard-R-CLI `src/core/mcp/config.ts:46` — McpServerTransport @ 51bee17
- [ ] iyulab/memory-indexer `tools/McpServer/McpServerTransport.cs:8` — McpServerTransport @ e3bf694
- [ ] knacklabs/gantry `apps/core/src/domain/mcp/mcp-servers.ts:48` — McpServerTransport @ 278b436
- [ ] larksuite/lark-openapi-mcp `src/mcp-server/shared/types.ts:28` — McpServerTransport @ 2192035
- [ ] massmr/ewokbot `src/mcp/server-config.ts:6` — McpServerTransport @ d82e406
- [ ] mdennis281/dispatch `packages/shared/src/mcp.ts:73` — McpServerTransport @ 970f277
- [ ] mirri-ai/mirricode `packages/protocol/src/tool.ts:24` — McpServerTransport @ ce6231d
- [ ] modelcontextprotocol-ce/go-sdk `spec/transport.go:75` — McpServerTransport @ 0d9909e
- [ ] opensourceops/agentctl `src/mcp.ts:342` — McpServerTransport @ cde5370
- [ ] tddt/AgentFlyer `src/mcp/types.ts:117` — McpServerTransport @ 374cc0d
- [ ] terion-labs/asura `src/Asura.Core/McpServerTransport.cs:59` — McpServerTransport @ 2c9e285
- [ ] xjtu-wang/DigAgent `src/digagent/mcp_models.py:49` — McpServerTransport @ ed833bf
- [ ] Yuyz0112/dewhale `src/types.ts:41` — McpServerTransport @ 2e11c0c
- [ ] colzzky/AgenticMCP `src/mcp/types.ts:8` — McpServerTransport @ 23214d4
- [ ] bluethenics/adcode `apps/server/src/mcp/McpToolExposure.ts:93` — McpToolExposure @ e1f056c
- [ ] krl-gr/upcomputer `apps/server/src/mcp/McpToolExposure.ts:137` — McpToolExposure @ 9647e64
- [ ] orq-ai/orq-node `src/models/components/mcptoolexposure.ts:90` — McpToolExposure @ 357faa6
- [ ] orq-ai/orq-python `src/orq_ai_sdk/models/mcptoolexposure.py:27` — McpToolExposure @ f446c2a
- [ ] 0xsline/OpenChatCut `server/external-agent/mcp-tool-exposure.ts:108` — McpToolExposure @ 1d555c2
- [ ] AnnaSuSu/Cadro `apps/server/src/mcp/McpToolExposure.ts:63` — McpToolExposure @ 78bce19
- [ ] caopulan/Bottega `apps/server/src/mcp/McpToolExposure.ts:63` — McpToolExposure @ 5d5a388
- [ ] deathemperor/infinitus `apps/server/src/mcp/McpToolExposure.ts:93` — McpToolExposure @ 65277f4
- [ ] dimaggi-ai/d4research `apps/server/src/mcp/McpToolExposure.ts:93` — McpToolExposure @ cdab63b
- [ ] edgyarmati/gedcode `apps/server/src/mcp/McpToolExposure.ts:93` — McpToolExposure @ 96b8896
- [ ] feelmypain/zerocode `apps/server/src/mcp/McpToolExposure.ts:63` — McpToolExposure @ db619ba
- [ ] ferax564/OrbiWork `apps/server/src/mcp/McpToolExposure.ts:63` — McpToolExposure @ d274586
- [ ] NateWeav/t3code-hermes `apps/server/src/mcp/McpToolExposure.ts:93` — McpToolExposure @ 1836418
- [ ] pangramlabs/t3code-project-hub `apps/server/src/mcp/McpToolExposure.ts:147` — McpToolExposure @ af76318
- [ ] RudyCity/superagent `src/core/mcp/mcpToolExposure.ts:41` — McpToolExposure @ b8b5800
- [ ] Saikrishna-Ambeti/kairo `apps/server/src/mcp/McpToolExposure.ts:63` — McpToolExposure @ f2cfca1
- [ ] shxuryaaz/poseidon `apps/server/src/mcp/McpToolExposure.ts:63` — McpToolExposure @ a8fe154
- [ ] supabitapp/supaterm `apps/server/src/mcp/McpToolExposure.ts:93` — McpToolExposure @ 6b97ce1
- [ ] sylin-org/koan-framework `src/Koan.Mcp/Initialization/McpToolExposure.cs:15` — McpToolExposure @ c7dd101
- [ ] useLexora/Lexora `apps/buddy/shared/connectors/mcpToolExposure.ts:2` — McpToolExposure @ b7297ae
- [ ] Willen131/Co-op-Code `apps/server/src/mcp/McpToolExposure.ts:65` — McpToolExposure @ f98e785
- [ ] ZelinZhu-Richard/z9code `apps/server/src/mcp/McpToolExposure.ts:63` — McpToolExposure @ 6fcdd6f
- [ ] zhenyu-cpu/z3code `apps/server/src/mcp/McpToolExposure.ts:93` — McpToolExposure @ 7b81cc5
- [ ] pingdotgg/t3code `apps/server/src/mcp/toolkits/html/tools.ts:77` — HTML_RENDER_TOOL_NAME @ 9077b83
- [ ] krl-gr/upcomputer `apps/server/src/mcp/toolkits/html/tools.ts:79` — HTML_RENDER_TOOL_NAME @ 9647e64
- [ ] raylee-ai/lancer `apps/server/src/mcp/toolkits/html/tools.ts:78` — HTML_RENDER_TOOL_NAME @ 78307bf
- [ ] pingdotgg/t3code `apps/server/src/scheduledTasks/ScheduledTaskService.ts:1774` — ScheduledTaskService @ 9077b83
- [ ] router-for-me/CLIProxyAPI `internal/api/handlers/management/plugin_quota.go:61` — FetchCredentialQuota @ 8aaf875
- [ ] router-for-me/CLIProxyAPIHome `internal/cluster/management/quota_v8.go:63` — FetchCredentialQuota @ c822060
- [ ] 265866/taproot `internal/api/handlers/management/plugin_quota.go:61` — FetchCredentialQuota @ 68d53c8
- [ ] 6c696e68/CLIProxyAPI-keyrelay `internal/api/handlers/management/plugin_quota.go:61` — FetchCredentialQuota @ f0af2f5
- [ ] aikins01/CLIProxyAPI `internal/api/handlers/management/plugin_quota.go:58` — FetchCredentialQuota @ ac02da6
- [ ] ANG-Ventures/CLIProxyAPI `internal/api/handlers/management/plugin_quota.go:59` — FetchCredentialQuota @ 4a2c818

## Resolve gaps

- [ ] Which T3 Code surfaces expose MCP servers and tools, HTML previews, scheduled tasks and external alerts?: McpServerTransport; McpToolExposure; HTML_RENDER_TOOL_NAME; ScheduledTaskService — read `ThinkInAIXYZ/deepchat:src/shared/agentTools.ts`, `ThinkInAIXYZ/deepchat:src/main/agent/dim/htmlRender.ts`, `ThinkInAIXYZ/deepchat:src/shared/agentHtmlRenderTool.ts`

## Before implementing

- [ ] Read each verified file in its surrounding context and note deviations between repositories.
- [ ] Keep supported findings, leads and assumptions separate in the implementation notes.
