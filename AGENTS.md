# Kessetsu AI Agent Rules

You are an AI agent assigned to Kessetsu, or continuing an earlier session. Kessetsu is a circuit-engineering platform with SPICE-based simulation and automatic schematic layout.

## Required first steps

1. **Read the constitution first:** read `docs/architecture.md` completely and retain the project context.
2. **Read product documentation next:** read `docs/README.md` and `CHANGELOG.md` for public behavior and version status. If `git config --local --get kessetsu.privatePlan` returns a path, read that local plan for the current development phase and ordered tasks. Never publish that path or its contents. If no local plan is configured, discuss task scope through the contributor process; do not invent internal priorities.
3. **Do not skip phases.** A later phase must not begin until every task and acceptance gate in the preceding phase is complete.

## Non-negotiable rules

1. **SPICE node naming:** keep the node-naming algorithm in `graph.rs` deterministic. User-named nets take precedence over automatic names according to the canonical rules; ambiguities produce diagnostics.
2. **Orientation and routing:** the canonical schematic engine is `schematic.rs` (Schematic IR `kessetsu.schematic.v3`, orientation-aware placement and routing); `layout.rs` is only a legacy characterization baseline. When adding a component, follow the shared component catalog in `core/src/component.rs`, including pin sides, coordinates and signal/through metadata.
3. **IR is the single source of truth:** every backend (SPICE, layout, ERC, JSON) consumes Circuit IR from `ir.rs`. Never generate backend output directly from the AST.
4. **ERC, not DRC:** schematic-level checks are called **ERC** (Electrical Rules Check) and belong in `erc.rs`.
5. **Proportionate verification:** select checks according to the changed behavior and risk. Documentation-only or deployment-setting changes need focused validation, not the entire test suite or a wait for remote CI. Run `powershell -ExecutionPolicy Bypass -File scripts/verify.ps1` from the repository root for substantial cross-cutting changes and release candidates; reuse green evidence when the verified source is unchanged. Use `-SkipNpmInstall` only when appropriate during iteration; a required final canonical run uses the full command. Record exactly what was checked, without implying unrun tests passed.
6. **Backward compatibility:** new syntax must not break existing `examples/*.kess` files.

## Multi-agent delegation workflow

Any capable agent may act as lead; workers are optional and tool-dependent.

1. **Lead agent (the primary conversation agent):** owns planning, architecture, cross-cutting design decisions, complex debugging, integration, review of every worker output, canonical verification and final sign-off.
2. **Workers (when the environment provides them):** native subagents, or Gemini models through the Antigravity `agy` CLI (`agy --print "<task>" --model <model-id>`; `agy models` lists IDs). Use workers for bounded research, implementation, test authoring, independent review, or as a fresh-context "newcomer" that must succeed from public docs alone. Headless `agy` auto-denies tool permissions that are not allowed in its settings, so a read-only reviewer should receive the needed context in its prompt.
3. **Guardrails:**
   - **No trivial delegation:** do not spawn workers for tiny edits or quick lookups.
   - **Disjoint scopes:** parallel workers never edit the same files or make competing architectural decisions.
   - **Mandatory lead review:** inspect worker diffs, test results and claims before treating delegated work as complete.
   - **Privacy:** never pass the private plan, its path or personal data to a worker unless the owner approved that use.

## Work tracking

After each completed change, update the configured local execution plan and mark only proven checkboxes as `[x]`. Keep public guides and the changelog aligned with delivered behavior. Keep plans outside the repository; do not include them in commits, release archives, logs or public issue text.

Following these rules preserves Kessetsu's architecture and auditable development history.
