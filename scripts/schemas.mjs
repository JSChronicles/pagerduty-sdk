// Run from the repository root with Node 22+. No PagerDuty credentials required.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { isDeepStrictEqual } from "node:util";
import assert from "node:assert/strict";

const pinFile = "scripts/schema-revision.txt";
const pin = readFileSync(pinFile, "utf8").trim();
const [, , mode = "check", revision] = process.argv;
assert(["check", "update", "verify"].includes(mode));
const commit = mode === "update" ? revision : pin;
assert.match(commit ?? "", /^[0-9a-f]{40}$/);
mkdirSync("target", { recursive: true });

async function download(folder, ref) {
  const url = "https://raw.githubusercontent.com/PagerDuty/api-schema/" + ref +
    "/reference/" + folder + "/openapiv3.json";
  const response = await fetch(url, { signal: AbortSignal.timeout(30000) });
  if (!response.ok) throw new Error(folder + " download failed with HTTP " + response.status);
  const spec = await response.json();
  assert(spec.openapi.startsWith("3.") && spec.paths);
  return spec;
}

function routes(spec) {
  return new Set(Object.entries(spec.paths).flatMap(([path, entry]) =>
    Object.keys(entry).filter(verb => /^(get|post|patch|put|delete|head|options)$/.test(verb))
      .map(verb => verb.toUpperCase() + " " + path)));
}

for (const folder of ["REST", "scim", "events-v2"]) {
  const spec = await download(folder, commit);
  writeFileSync("target/" + folder + ".json", JSON.stringify(spec));
  console.log(folder, routes(spec).size, "operations at", commit);
  if (mode !== "check") continue;
  const latest = await download(folder, "main");
  if (!isDeepStrictEqual(spec, latest)) {
    const before = routes(spec), after = routes(latest);
    console.error(folder + " upstream schema changed. Review models, operations and examples.");
    for (const route of before) if (!after.has(route)) console.error("Removed", route);
    for (const route of after) if (!before.has(route)) console.error("Added", route);
    process.exitCode = 1;
  }
}

execFileSync(process.execPath, ["scripts/generate-rest.mjs"], { stdio: "inherit" });
if (mode === "update") writeFileSync(pinFile, commit + "\n");
else execFileSync("git", ["diff", "--exit-code", "--stat", "--", "src/operations.rs",
  "src/model_defs.rs", "src/typed_operations.rs"], { stdio: "inherit" });
