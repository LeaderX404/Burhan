import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { mkdtempSync, rmSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { tmpdir } from "node:os";

const root = fileURLToPath(new URL("../", import.meta.url));
const app = join(root, "apps/na7w.burhan");
const corpus = JSON.parse(await readFile(join(root, "tests/na7w_dialogue_coverage.json"), "utf8"));
const packageDir = mkdtempSync(join(tmpdir(), "burhan-na7w-coverage-"));
const packageFile = join(packageDir, "na7w.brh");
const build = spawnSync(join(root, "tools/burhan"), ["package", app, packageFile], {
    encoding: "utf8",
    timeout: 60000
});
assert.ifError(build.error);
assert.equal(build.status, 0, build.stderr);
process.on("exit", () => rmSync(packageDir, { recursive: true, force: true }));

function turn(action, state, text) {
    const input = ["@burhan-dialog-v1", action, state, text].join("\n") + "\n";
    const result = spawnSync(join(root, "tools/burhan"), ["exec", packageFile], {
        input,
        encoding: "utf8",
        timeout: 30000
    });
    assert.ifError(result.error);
    assert.equal(result.status, 0, result.stderr);
    return JSON.parse(result.stdout.trim());
}

test("na7w coverage corpus has a balanced, explicit contract", () => {
    assert.equal(corpus.version, 1);
    assert.ok(Array.isArray(corpus.cases) && corpus.cases.length > 0);
    const ids = corpus.cases.map(item => item.id);
    assert.equal(new Set(ids).size, ids.length, "case IDs must be unique");

    const requiredPhenomena = ["question", "indirect-request", "negation", "prohibition", "conjugation", "pronoun", "context", "plural"];
    const presentPhenomena = new Set(corpus.cases.flatMap(item => item.phenomena));
    for (const phenomenon of requiredPhenomena) {
        assert.ok(presentPhenomena.has(phenomenon), `missing benchmark slice: ${phenomenon}`);
    }

    for (const locale of ["msa", "egyptian"]) {
        for (const status of ["supported", "expected-abstain"]) {
            assert.ok(corpus.cases.some(item => item.locale === locale && item.status === status),
                `missing ${status} cases for ${locale}`);
        }
    }
});

test("MSA لا يساوي is not misread as a prohibitive لا in a print request", () => {
    const response = turn("command", "", "اطبع لا يساوي");
    assert.equal(response.kind, "confirm");
    assert.equal(response.output, "");
});

for (const item of corpus.cases) {
    test(`na7w coverage: ${item.id}`, () => {
        let state = "";
        for (const [index, step] of item.steps.entries()) {
            const label = `${item.id} turn ${index + 1}: ${step.text}`;
            const action = step.action ?? "command";
            const response = turn(action, state, step.text);
            state = response.state;

            assert.equal(response.kind, step.expect.kind, label);
            if (step.expect.questionIncludes !== undefined) {
                assert.ok(response.question.includes(step.expect.questionIncludes),
                    `${label}; question was ${JSON.stringify(response.question)}`);
            }
            if (step.expect.output !== undefined) {
                assert.equal(response.output, step.expect.output, label);
            }
            if (response.kind !== "done") {
                assert.equal(response.output, "", `${label}; non-completed turns must have no output`);
            }
            if (item.status === "expected-abstain" && step.setup !== true) {
                assert.notEqual(response.kind, "done", `${label}; unsupported input must never execute`);
                assert.equal(response.output, "", `${label}; abstention must have no output`);
            }
            if (action === "command" && response.kind === "confirm") {
                assert.equal(response.output, "", `${label}; no action before explicit confirmation`);
            }
        }
    });
}
