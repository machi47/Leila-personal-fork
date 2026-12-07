import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

// Use the launcher's existing compiler so this test runs on Node 20 as well as
// newer Node releases, without a loader or a separate test dependency.
const source = await readFile(new URL("../src/lib/settings-save-queue.ts", import.meta.url), "utf8");
const compiled = ts.transpileModule(source, {
  compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ES2022 },
  fileName: "settings-save-queue.ts",
});
const { SettingsSaveQueue } = await import(`data:text/javascript;base64,${Buffer.from(compiled.outputText).toString("base64")}`);

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

const turn = () => new Promise((resolve) => setImmediate(resolve));
const view = (options, extra = {}) => ({ config: { options, installDir: "unchanged" }, ...extra });

test("a launch during the debounce interval first saves the latest visible choice", async () => {
  const operations = [];
  const queue = new SettingsSaveQueue(async (options) => {
    operations.push(["save", options]);
    return view(options);
  });
  queue.initialize({ fg: "on", starter: null });
  queue.update({ fg: "off", starter: null });
  await queue.afterSave(async () => { operations.push(["launch"]); });
  assert.deepEqual(operations, [["save", { fg: "off", starter: null }], ["launch"]]);
  assert.equal(queue.dirty, false);
});

test("writes never overlap and the launch barrier includes a newer edit during an in-flight save", async () => {
  const first = deferred();
  const second = deferred();
  const writes = [];
  const queue = new SettingsSaveQueue(async (options) => {
    writes.push(options);
    return writes.length === 1 ? first.promise : second.promise;
  });
  queue.update({ fg: "on" });
  const autosave = queue.flush();
  await turn();
  queue.update({ fg: "off" });
  let launched = false;
  const launch = queue.afterSave(async () => { launched = true; });
  assert.deepEqual(writes, [{ fg: "on" }]);
  first.resolve(view({ fg: "on" }));
  await turn();
  assert.deepEqual(writes, [{ fg: "on" }, { fg: "off" }]);
  assert.equal(launched, false);
  second.resolve(view({ fg: "off" }));
  await Promise.all([autosave, launch]);
  assert.equal(launched, true);
  assert.deepEqual(queue.options, { fg: "off" });
});

test("old save responses and status refreshes cannot clobber current options", async () => {
  const queue = new SettingsSaveQueue(async (options) => view(options));
  queue.initialize({ fg: "on" });
  queue.update({ fg: "off" });
  assert.deepEqual(queue.reconcile(view({ fg: "on" }, { shadersReady: true })),
    view({ fg: "off" }, { shadersReady: true }));
  await queue.flush();
  // An earlier state request can resolve even after the newest write completed.
  assert.deepEqual(queue.reconcile(view({ fg: "on" })).config.options, { fg: "off" });
});

test("a no-op launch barrier cannot replay a saved View after a folder or shader refresh", async () => {
  const queue = new SettingsSaveQueue(async (options) => view(options));
  queue.update({ fg: "off" });
  const saved = await queue.flush();
  assert.equal(saved.revision, 1);
  let current = queue.reconcile({ config: { options: { fg: "off" }, installDir: "new-folder" }, shadersReady: false });
  await queue.afterSave(async (next) => {
    if (next) current = queue.reconcile(next.result);
  });
  assert.equal(current.config.installDir, "new-folder");
  assert.equal(current.shadersReady, false);
  assert.equal(await queue.flush(), undefined);
});

test("a failed write blocks launch and is retained for a successful explicit retry", async () => {
  let attempts = 0;
  let launches = 0;
  const queue = new SettingsSaveQueue(async (options) => {
    if (++attempts === 1) throw new Error("disk full");
    return view(options);
  });
  queue.update({ fg: "off" });
  await assert.rejects(queue.afterSave(async () => { launches += 1; }), /disk full/);
  assert.equal(launches, 0);
  assert.equal(queue.dirty, true);
  await queue.afterSave(async () => { launches += 1; });
  assert.equal(attempts, 2);
  assert.equal(launches, 1);
  assert.equal(queue.dirty, false);
});

test("failure of an older write blocks every waiter and retries the newest choice", async () => {
  const failed = deferred();
  const writes = [];
  const queue = new SettingsSaveQueue(async (options) => {
    writes.push(options);
    return writes.length === 1 ? failed.promise : view(options);
  });
  queue.update({ fg: "on" });
  const autosave = queue.flush();
  await turn();
  queue.update({ fg: "off" });
  let launched = false;
  const launch = queue.afterSave(async () => { launched = true; });
  const autosaveFailed = assert.rejects(autosave, /write failed/);
  const launchFailed = assert.rejects(launch, /write failed/);
  failed.reject(new Error("write failed"));
  await Promise.all([autosaveFailed, launchFailed]);
  assert.equal(launched, false);
  assert.deepEqual(queue.options, { fg: "off" });
  await queue.afterSave(async () => { launched = true; });
  assert.deepEqual(writes, [{ fg: "on" }, { fg: "off" }]);
  assert.equal(launched, true);
});

test("starter-dialog choice uses the same queue after an older options write", async () => {
  const older = deferred();
  const writes = [];
  const queue = new SettingsSaveQueue(async (options) => {
    writes.push(options);
    return writes.length === 1 ? older.promise : view(options);
  });
  queue.update({ fg: "off", starter: null });
  const autosave = queue.flush();
  await turn();
  queue.update({ ...queue.options, starter: false });
  let built = false;
  const build = queue.afterSave(async () => { built = true; });
  older.resolve(view({ fg: "off", starter: null }));
  await Promise.all([autosave, build]);
  assert.deepEqual(writes, [{ fg: "off", starter: null }, { fg: "off", starter: false }]);
  assert.equal(built, true);
});

test("rapid edits coalesce to the final choice and snapshots cannot be mutated by callers", async () => {
  const writes = [];
  const queue = new SettingsSaveQueue(async (options) => { writes.push(options); return view(options); });
  const first = { graphics: { sharpness: 0.1 } };
  queue.update(first);
  first.graphics.sharpness = 0.9;
  assert.equal(queue.options.graphics.sharpness, 0.1);
  queue.update({ graphics: { sharpness: 0.3 } });
  queue.update({ graphics: { sharpness: 0.5 } });
  await queue.flush();
  assert.deepEqual(writes, [{ graphics: { sharpness: 0.5 } }]);
});
