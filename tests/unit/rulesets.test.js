import { test, describe } from "node:test";
import assert from "node:assert/strict";
import * as rulesets from "../../src/lib/settings/rulesets.js";
import { fakeClient } from "../helpers/fake-github.js";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import YAML from "yaml";

const repo = { owner: "o", name: "r" };

const DESIRED_PROTECT = {
  name: "protect",
  target: "branch",
  enforcement: "active",
  conditions: { ref_name: { include: ["~DEFAULT_BRANCH"], exclude: [] } },
  rules: [
    { type: "deletion" },
    { type: "pull_request", parameters: { required_approving_review_count: 1 } },
  ],
};

/** A realistic GET /rulesets/{id} payload with server-populated defaults. */
const LIVE_PROTECT = {
  id: 77,
  name: "protect",
  target: "branch",
  source_type: "Repository",
  source: "o/r",
  enforcement: "active",
  conditions: { ref_name: { exclude: [], include: ["~DEFAULT_BRANCH"] } },
  rules: [
    {
      type: "pull_request",
      parameters: {
        required_approving_review_count: 1,
        dismiss_stale_reviews_on_push: false,
        required_reviewers: [],
        allowed_merge_methods: ["merge", "squash", "rebase"],
      },
    },
    { type: "deletion" },
  ],
  bypass_actors: [],
  node_id: "RRS_x",
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-01T00:00:00Z",
  current_user_can_bypass: "never",
  _links: { self: { href: "https://api.example.test/repos/o/r/rulesets/77" } },
};

function desired(list, extra = {}) {
  return rulesets.loadDesired({ version: 1, rulesets: list, ...extra });
}

describe("rulesets.loadDesired", () => {
  test("defaults to declared comparison and no prune", () => {
    const d = desired([DESIRED_PROTECT]);
    assert.equal(d.mode, "declared");
    assert.equal(d.prune, false);
    assert.deepEqual(d.rulesets[0].bypass_actors, []);
  });
  test("validates target, enforcement, rules, and uniqueness", () => {
    assert.throws(() => desired([{ ...DESIRED_PROTECT, target: "repo" }]), /target must be one of/);
    assert.throws(() => desired([{ ...DESIRED_PROTECT, enforcement: "on" }]), /enforcement must be one of/);
    assert.throws(() => desired([{ ...DESIRED_PROTECT, rules: undefined }]), /rules must be an array/);
    assert.throws(() => desired([DESIRED_PROTECT, DESIRED_PROTECT]), /duplicate ruleset name/);
    assert.throws(() => desired([DESIRED_PROTECT], { comparison: "fuzzy" }), /comparison must be/);
  });
});

describe("rulesets.normalizeRuleset", () => {
  test("drops server fields and nulls, keeps declared body", () => {
    const n = rulesets.normalizeRuleset({ ...LIVE_PROTECT, conditions: { ...LIVE_PROTECT.conditions, repository_name: null } });
    assert.deepEqual(Object.keys(n).sort(), ["bypass_actors", "conditions", "enforcement", "name", "rules", "target"]);
    assert.equal("repository_name" in n.conditions, false);
  });
});

describe("rulesets.plan", () => {
  test("rejects duplicate live names regardless of declaration, pruning, or order", () => {
    const first = { ...rulesets.normalizeRuleset(LIVE_PROTECT), id: 77 };
    const second = { ...first, id: 88, enforcement: "disabled" };
    for (const prune of [false, true]) {
      for (const declared of [[], [DESIRED_PROTECT]]) {
        for (const live of [[first, second], [second, first]]) {
          assert.throws(() => rulesets.plan(desired(declared, { prune }), live), (err) => {
            assert.match(err.message, /duplicate live ruleset name "protect"/);
            assert.match(err.message, /77/);
            assert.match(err.message, /88/);
            return true;
          });
        }
      }
    }
  });

  test("declared mode tolerates server defaults and rule order", () => {
    const ops = rulesets.plan(desired([DESIRED_PROTECT]), [{ ...rulesets.normalizeRuleset(LIVE_PROTECT), id: 77 }]);
    assert.deepEqual(
      ops.map((o) => o.type),
      ["noop"],
    );
    assert.equal(ops[0].id, 77);
  });

  test("strict mode reports server defaults as drift", () => {
    const ops = rulesets.plan(
      desired([DESIRED_PROTECT], { comparison: "strict" }),
      [{ ...rulesets.normalizeRuleset(LIVE_PROTECT), id: 77 }],
    );
    assert.equal(ops[0].type, "update");
    assert.ok(ops[0].changes.length > 0);
  });

  test("detects a changed declared parameter", () => {
    const changed = structuredClone(DESIRED_PROTECT);
    changed.rules[1].parameters.required_approving_review_count = 2;
    const ops = rulesets.plan(desired([changed]), [{ ...rulesets.normalizeRuleset(LIVE_PROTECT), id: 77 }]);
    assert.equal(ops[0].type, "update");
    assert.equal(ops[0].changes[0].path, "/rules");
  });

  test("detects enforcement change", () => {
    const ops = rulesets.plan(
      desired([{ ...DESIRED_PROTECT, enforcement: "disabled" }]),
      [{ ...rulesets.normalizeRuleset(LIVE_PROTECT), id: 77 }],
    );
    assert.deepEqual(ops[0].changes, [{ path: "/enforcement", from: "active", to: "disabled" }]);
  });

  test("creates missing and reports undeclared as unmanaged or delete", () => {
    const live = [{ ...rulesets.normalizeRuleset({ ...LIVE_PROTECT, name: "legacy" }), id: 5 }];
    assert.deepEqual(
      rulesets.plan(desired([DESIRED_PROTECT]), live).map((o) => [o.type, o.name]),
      [
        ["create", "protect"],
        ["unmanaged", "legacy"],
      ],
    );
    assert.deepEqual(
      rulesets.plan(desired([DESIRED_PROTECT], { prune: true }), live).map((o) => [o.type, o.name, o.id]),
      [
        ["create", "protect", undefined],
        ["delete", "legacy", 5],
      ],
    );
  });
});

describe("rulesets.fetchActual / apply", () => {
  test("fetchActual lists then fetches each ruleset by id", async () => {
    const { client, calls } = fakeClient({
      "GET /repos/o/r/rulesets": [{ id: 77, name: "protect" }],
      "GET /repos/o/r/rulesets/77": LIVE_PROTECT,
    });
    const out = await rulesets.fetchActual(client, repo);
    assert.equal(out.length, 1);
    assert.equal(out[0].id, 77);
    assert.equal("_links" in out[0], false);
    assert.equal(calls[0].query.includes_parents, "false");
  });

  test("apply posts creates, puts updates by id, deletes by id", async () => {
    const { client, calls } = fakeClient({
      "POST /repos/o/r/rulesets": { status: 201, body: { id: 1 } },
      "PUT /repos/o/r/rulesets/77": { status: 200, body: {} },
      "DELETE /repos/o/r/rulesets/5": { status: 204, body: "" },
    });
    const live = [
      { ...rulesets.normalizeRuleset({ ...LIVE_PROTECT, enforcement: "disabled" }), id: 77 },
      { ...rulesets.normalizeRuleset({ ...LIVE_PROTECT, name: "legacy" }), id: 5 },
    ];
    const ops = rulesets.plan(desired([DESIRED_PROTECT, { ...DESIRED_PROTECT, name: "tags", target: "tag" }], { prune: true }), live);
    const results = await rulesets.apply(client, repo, ops);
    assert.deepEqual(
      calls.map((c) => `${c.method} ${c.path}`),
      ["PUT /repos/o/r/rulesets/77", "POST /repos/o/r/rulesets", "DELETE /repos/o/r/rulesets/5"],
    );
    assert.equal(calls[0].body.enforcement, "active");
    assert.equal(calls[1].body.name, "tags");
    assert.equal(results.filter((r) => r.status === "applied").length, 3);
  });
});

describe("rulesets.exportDesired", () => {
  test("round-trips to a noop plan", () => {
    const live = [{ ...rulesets.normalizeRuleset(LIVE_PROTECT), id: 77 }];
    const exported = rulesets.exportDesired(live);
    assert.equal(exported.comparison, "declared");
    assert.equal("id" in exported.rulesets[0], false);
    const ops = rulesets.plan(rulesets.loadDesired(exported), live);
    assert.deepEqual(
      ops.map((o) => o.type),
      ["noop"],
    );
  });
});

describe("rulesets bypass_actors visibility", () => {
  const { bypass_actors: _hidden, ...LIVE_HIDDEN } = LIVE_PROTECT;
  const fetchHidden = async () => {
    const { client } = fakeClient({
      "GET /repos/o/r/rulesets": [{ id: 77, name: "protect" }],
      "GET /repos/o/r/rulesets/77": LIVE_HIDDEN,
    });
    return rulesets.fetchActual(client, repo);
  };

  test("a live response without bypass_actors is marked unreadable, not empty", async () => {
    const [live] = await fetchHidden();
    assert.equal("bypass_actors" in live, false);
    assert.deepEqual(live.unreadable, ["bypass_actors"]);
  });

  test("an unreadable field is reported as unverified instead of in sync", async () => {
    const live = await fetchHidden();
    const [op] = rulesets.plan(desired([{ ...DESIRED_PROTECT, bypass_actors: [] }]), live);
    assert.equal(op.type, "noop");
    assert.deepEqual(op.unverified, ["bypass_actors"]);
    const changed = rulesets.plan(desired([{ ...DESIRED_PROTECT, enforcement: "disabled" }]), live);
    assert.equal(changed[0].type, "update");
    assert.deepEqual(changed[0].unverified, ["bypass_actors"]);
    assert.ok(!changed[0].changes.some((c) => c.path === "/bypass_actors"));
  });

  test("visible bypass actors are compared as before", async () => {
    const { client } = fakeClient({
      "GET /repos/o/r/rulesets": [{ id: 77, name: "protect" }],
      "GET /repos/o/r/rulesets/77": { ...LIVE_PROTECT, bypass_actors: [{ actor_id: 5, actor_type: "Team", bypass_mode: "always" }] },
    });
    const live = await rulesets.fetchActual(client, repo);
    const [op] = rulesets.plan(desired([DESIRED_PROTECT]), live);
    assert.equal(op.type, "update");
    assert.equal(op.unverified, undefined);
    assert.ok(op.changes.some((c) => c.path === "/bypass_actors"));
  });

  test("export refuses to record a value the token could not read", async () => {
    const live = await fetchHidden();
    assert.throws(() => rulesets.exportDesired(live), /bypass_actors not readable with this token/);
  });
});

test("every declared required check is a job that runs on pull requests", () => {
  // A required check that no job reports blocks every PR, so the workflow comes first.
  const root = fileURLToPath(new URL("../..", import.meta.url));
  const dir = path.join(root, ".github/workflows");
  const reported = new Set();
  for (const file of fs.readdirSync(dir).filter((f) => /\.ya?ml$/.test(f))) {
    const doc = YAML.parse(fs.readFileSync(path.join(dir, file), "utf8"));
    const on = doc?.on ?? doc?.[true];
    const triggers = typeof on === "string" ? [on] : Array.isArray(on) ? on : Object.keys(on ?? {});
    if (!triggers.includes("pull_request")) continue;
    for (const [id, job] of Object.entries(doc.jobs ?? {})) reported.add(job?.name ?? id);
  }
  const declared = JSON.parse(fs.readFileSync(path.join(root, ".github/control-plane/settings/rulesets.json"), "utf8"));
  const required = declared.rulesets.flatMap((r) => r.rules ?? [])
    .filter((rule) => rule.type === "required_status_checks")
    .flatMap((rule) => rule.parameters.required_status_checks.map((c) => c.context));
  const main = declared.rulesets.find((r) => r.enforcement === "active" &&
    r.target === "branch" && r.conditions.ref_name.include.includes("~DEFAULT_BRANCH"));
  const checks = main.rules.find((r) => r.type === "required_status_checks").parameters;
  assert.equal(checks.strict_required_status_checks_policy, true);
  for (const name of ["test", "validate-examples", "lint-workflows", "firmware", "task-gate", "dependency-review"]) {
    assert.ok(checks.required_status_checks.some((c) => c.context === name), name);
  }
  assert.deepEqual(required.filter((c) => !reported.has(c)), []);
});

test("dependency review runs on all PRs and blocks high severity findings", () => {
  const file = new URL("../../.github/workflows/ci.yml", import.meta.url);
  const ci = YAML.parse(fs.readFileSync(file, "utf8"));
  assert.ok(Object.hasOwn(ci.on, "pull_request"));
  assert.equal(ci.on.pull_request, null, "do not filter required jobs by path or branch");
  const job = ci.jobs["dependency-review"];
  assert.equal(job.if, "${{ github.event_name == 'pull_request' }}");
  assert.equal(job["continue-on-error"] ?? false, false);
  const review = job.steps.find((step) => step.uses?.startsWith("actions/dependency-review-action@"));
  assert.ok(review);
  assert.equal(review.if, undefined);
  assert.equal(review["continue-on-error"] ?? false, false);
  assert.equal(review.with["fail-on-severity"], "high");
});
