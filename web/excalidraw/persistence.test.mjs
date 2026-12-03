import test from "node:test";
import assert from "node:assert/strict";
import { IDBFactory } from "fake-indexeddb";
import { createStore, createAutosaver, validateScene } from "./persistence.mjs";
const scene = (n) => JSON.stringify({ type: "excalidraw", version: 2, elements: [{ id: `shape-${n}` }], appState: { viewBackgroundColor: "#11191c" }, files: {} });
test("scene persistence survives reopening and rejects invalid replacement", async () => {
  const idb = new IDBFactory(); const store = createStore(idb);
  assert.equal(await store.load(), null);
  await store.save(scene(1));
  await store.saveLibrary(JSON.stringify([{id:"library-one",elements:[]}]));
  await assert.rejects(store.save("bad data"));
  assert.equal((await store.load()).elements[0].id, "shape-1");
  await store.close();
  const reopened = createStore(idb); assert.equal((await reopened.load()).elements[0].id, "shape-1"); await reopened.close();
  const libraryStore=createStore(idb);assert.equal((await libraryStore.loadLibrary())[0].id,"library-one");await libraryStore.close();
  assert.throws(() => validateScene(JSON.stringify({ type: "excalidraw", elements: new Array(20001).fill({}), appState: {}, files: {} })));
});
test("rapid changes coalesce and close flush waits for the final commit", async () => {
  const writes = []; let finish;
  const saver = createAutosaver(async text => { await new Promise(resolve => finish = resolve); writes.push(text); });
  saver.schedule("first"); saver.schedule("second");
  let done = false; const flushing = saver.flush().then(() => done = true);
  await new Promise(resolve => setTimeout(resolve, 0)); assert.equal(done, false);
  finish(); await flushing; assert.deepEqual(writes, ["second"]);
});
test("a failed old save never overwrites a newer queued scene", async () => {
  const writes = []; let rejectOld;
  const saver = createAutosaver(text => text === "old" ? new Promise((_, reject) => rejectOld = reject) : Promise.resolve(writes.push(text)));
  saver.schedule("old"); const old = saver.flush().catch(() => {});
  await new Promise(resolve => setTimeout(resolve, 0));
  saver.schedule("new"); const fresh = saver.flush(); rejectOld(new Error("disk full"));
  await Promise.all([old, fresh]); assert.deepEqual(writes, ["new"]);
});
test("failed latest save is retained for an explicit retry", async () => {
  let fail = true; const writes = []; const saver = createAutosaver(async text => { if (fail) throw Error("quota"); writes.push(text); });
  saver.schedule("latest"); await assert.rejects(saver.flush()); fail = false; await saver.flush(); assert.deepEqual(writes, ["latest"]);
});
