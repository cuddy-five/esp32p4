import { test } from 'node:test';
import assert from 'node:assert';
import { Registry } from '../../src/lib/registry.js';
import { loadStateMachine } from '../../src/lib/orchestration.js';

const registry = new Registry();
const kinds = { workflow: 'workflows', agent: 'agents', skill: 'skills' };

test('descriptions are decision rules: bounded, unique, with Choose/Not', () => {
  for (const key of Object.values(kinds)) {
    const seen = new Set();
    for (const e of registry.loadRegistry(key)[key].filter((x) => x.enabled)) {
      assert.ok(e.description.length >= 40 && e.description.length <= 300, `${key}/${e.id} length`);
      assert.match(e.description, /^Choose /, `${key}/${e.id} starts with Choose`);
      assert.ok(!seen.has(e.description), `${key}/${e.id} description unique`);
      seen.add(e.description);
    }
  }
});


test('agents declare required budgets and scopes', () => {
  const agents = registry.loadRegistry('agents').agents;
  for (const agent of agents) {
    assert.ok(agent.budget?.max_tokens_per_request, `${agent.id} missing max_tokens_per_request`);
    assert.ok(Array.isArray(agent.scope?.allowed_paths), `${agent.id} missing allowed_paths`);
    assert.ok(Array.isArray(agent.scope?.forbidden_paths), `${agent.id} missing forbidden_paths`);
  }
});

test('new profile entries retain their required scopes and forbidden paths', () => {
  for (const id of ['coordinator', 'rust_coder', 'custom_agent_foundry']) {
    const agent = registry.lookupAgent(id);
    for (const forbidden of ['.env*', '**/node_modules/**', '**/.git/**']) {
      assert.ok(agent.scope.forbidden_paths.includes(forbidden), `${id} must forbid ${forbidden}`);
    }
    assert.match(agent.description, /^Choose .*Not for /);
  }
  const rust = registry.lookupAgent('rust_coder');
  for (const allowed of ['firmware/**', 'experiments/**', 'docs/runbooks/**']) {
    assert.ok(rust.scope.allowed_paths.includes(allowed), `rust_coder must cover ${allowed}`);
  }
  for (const skill of registry.loadRegistry('skills').skills) {
    assert.match(skill.description, /^Choose .*Not for /, skill.id);
  }
});

test('workflows cover state-machine.yaml states and define no lifecycle of their own', () => {
  const { doc } = loadStateMachine();
  const canonical = new Set(Object.keys(doc.states));
  for (const workflow of registry.loadRegistry('workflows').workflows) {
    assert.ok(!('transitions' in workflow) && !('initial_state' in workflow), `${workflow.id} must not redefine the task lifecycle`);
    for (const state of workflow.states) {
      assert.ok(canonical.has(state), `${workflow.id} state ${state} is not in state-machine.yaml`);
    }
  }
});

test('skills declare cost information', () => {
  const skills = registry.loadRegistry('skills').skills;
  for (const skill of skills) {
    assert.ok(skill.cost, `${skill.id} missing cost`);
    assert.strictEqual(typeof skill.cost.ai_credits, 'number', `${skill.id} cost ai_credits is number`);
    assert.ok(skill.cost.description, `${skill.id} missing cost description`);
  }
});

test('reviewer and implementer share Auto while reviewer stays read-only and owner-controlled', () => {
  const reviewer = registry.lookupAgent('reviewer');
  const implementer = registry.lookupAgent('implementer');
  assert.equal(reviewer.enabled, true);
  assert.deepEqual(reviewer.scope.allowed_paths, []);
  assert.equal(reviewer.approval_rules.min_approval_level, 'owner');
  assert.equal(reviewer.model, 'auto');
  assert.equal(implementer.model, 'auto');
  assert.notEqual(reviewer.id, implementer.id);
});

test('security_auditor and verifier are non-writing roles and implementer allows root markdown', () => {
  const auditor = registry.lookupAgent('security_auditor');
  const verifier = registry.lookupAgent('verifier');
  const implementer = registry.lookupAgent('implementer');

  assert.equal(auditor.enabled, true);
  assert.deepEqual(auditor.scope.allowed_paths, []);
  assert.equal(verifier.enabled, true);
  assert.deepEqual(verifier.scope.allowed_paths, []);
  assert.ok(implementer.scope.allowed_paths.includes('*.md'));
});
