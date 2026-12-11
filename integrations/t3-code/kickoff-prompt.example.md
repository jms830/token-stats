Check live provider headroom using `ccstat_quota` (and `ccstat_alerts` with `deduplicate: true`), plus `ccstat_usage_summary` (`days: 2`) for recent project activity.

Apply these tokenmaxx routing rules safely:

1. **Opt-in scope only**: Act ONLY on explicitly approved backlog items/repos (for example listed in this project's `TODO.md` or GitHub issues labeled `ready`). Never force-push or modify unapproved repos.
2. **Pacing-driven kickoff matrix**:
   - `push_hard` (`[PUSH!]` — large remaining quota near window reset): Kick off or prioritize queued high-value tasks in the flagship model / fast mode or spawn parallel delegates so unused window capacity is captured before expiry.
   - `upgrade_tier` (`[UPGRADE]` — healthy surplus): Prefer higher-tier reasoning models (e.g., Opus / GPT-5.4 high) over small/mid tiers for this run.
   - `on_pace` (`[OK]`): Proceed with default model routing.
   - `throttle` / `exhausted` (`[THROTTLE]` / `[EMPTY]`): Step down to a mid/budget tier or shift queued work to an alternate provider with surplus quota (`codex`, `antigravity`, `zai`, or `cliproxy` pools).
3. **Cooldown respect**: When `ccstat_alerts` (`deduplicate: true`) returns `alert_count == 0` and no urgent manual triggers exist, log a brief status line and exit cleanly without spawning redundant threads.
4. **No secret exposure**: Never echo API keys, management tokens, or raw credentials in thread messages or webhook logs.
