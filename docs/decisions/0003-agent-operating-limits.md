# ADR 0003: Agent operating limits

Status: retained owner decisions. Automated enforcement remains future work; ordinary owner-directed development uses the manual process.

## Current operating agreement (2026-10-29)

The owner selected plain-language essentials: outcome, scope, acceptance checks,
handoff/results and owner authority. Existing JSON contracts remain available
for explicit use; automated routing and extra contract requirements stay deferred.
Rust design choices require evidence, including entropy-source and conditioning
choices. Camera noise is not a mandatory entropy ingredient.

The reviewer may use shell inspection while remaining read-only. It must not
edit, create artifacts, run commands with unknown write effects or mutate remote
services. Profile instructions do not enforce filesystem isolation; actual
read-only sandbox/permission enforcement must be verified separately.

## Agreed operating limits

After plan approval, the team may implement, test, review, and repair within scope and enforced limits before presenting the human merge decision. Retain separate planner, implementer, reviewer, security auditor, and verifier roles, with task-specific expertise and tools.

Start with one implementation task at a time; independent reviews may run in parallel. Allow two automatic repair rounds per task. Allow one independent adjudication attempt for conflicting reviews, then escalate unresolved disagreement to the overseer. A majority vote cannot automatically dismiss a security finding.

Follow the owner's provider choice below. Existing Copilot paid usage may be consumed; no additional paid agent usage is authorized after it is exhausted.

## Specialist tools and review independence

Provide each role a small, well-scoped set of high-value skills and MCP tools, plus a few justified optional capabilities for plausible adjacent tasks. Do not load a large catalogue of unused skills. Select tools by demonstrated task fit and lightly customize skills with repository-specific routines, references, commands, failure checks, and evidence requirements. Catalogue breadth does not expand task scope, credential access, write permissions, or external-action authority. New permissions require owner approval.

Prepare specialist routines for the intended stateless, air-gapped Bitcoin Blake2b wallet: Rust no_std, UNIFIED_SIGHASH, ESP32P4 Touch with a 3.5-inch LCD and 5MP camera, and no Wi-Fi or BLE. These are owner requirements; verify exact board revision, camera module, protocol specifications, and the means of excluding radio operation before making implementation claims. Physical removal and software omission are candidate approaches, not established equivalent guarantees.

Review typical defects in this actual environment using appropriate specialists and trusted test vectors. The small hostile-input scope for the engineering control plane does not remove firmware parser, signing, or secret-handling checks. Use Coldcard, SeedSigner, Krux, and relevant privkeyio forks as design references where applicable; verify exact upstream/fork identity, revision, license, and protocol compatibility before adapting ideas or code.

### Owner-directed model choice and independent reviews

The owner chooses when to switch providers. The [wallet roadmap](../../ROADMAP.md#how-to-keep-the-roadmap-current)
records the current split. Use Astra for important implementation work
and Copilot for bounded assignments when the owner selects it. If the
requested model is unavailable, report the gap. Do not fall back to another
provider automatically. A request for a model does not establish which
model actually ran.

The 2026-12-23 Auto with Intelligence choice applies within Copilot. [Copilot Student](https://docs.github.com/en/copilot/get-started/plans)
offers automatic model selection. The underlying model may change. This decision
supersedes the different-family requirement for all reviews, including signing,
key handling, control-plane changes and the existing PSBT reader task in #42.
Keep earlier task records and objections as history.

A different producer in a fresh session reviews the plan. Separate producers
in fresh sessions perform code review, security audit and verification against
the same code revision. No one reviews their own work. Pass the work and
acceptance criteria without private reasoning. Record each producer, session
reference, observed model and family. Mark unavailable identities `unknown`.
A shared or unknown model family is acceptable. Missing independent review
still blocks progress.

The same model can miss the same bug twice. Use independently sourced test
cases and require the verifier to rerun the checks. Risk thresholds, scope,
spending limits, required audits and human approvals remain unchanged.

## Acceptance priorities and overseer interface

Prioritize functional reliability: appropriate specialists, useful tools and current workflows, successful handoffs, independent review, and demonstrated Rust no_std readiness. Evaluate capability through task outcomes rather than treating a new model, tool, or registry entry as proof of quality.

Keep hostile-input acceptance checks small and foundational. Preserve scope, approval, secret, and role boundaries; a broad adversarial research campaign is not a section-one priority. Order recovery work by estimated likelihood and impact, covering common failures first and selected advanced failures afterward. The ranking is a planning judgment until operational evidence exists.

GitHub Issues and PRs are the main overseer interface for plans, progress, escalations, evidence, and merge decisions. Provide authenticated halt/resume and a local emergency stop. A posted halt request is not proof that workers have stopped; report observed execution state.
