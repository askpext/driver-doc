export const MAX_SCENE_BYTES = 16 * 1024 * 1024;
export function validateScene(text) {
  if (typeof text !== "string" || new TextEncoder().encode(text).length > MAX_SCENE_BYTES) throw new Error("Canvas exceeds its 16 MiB local save limit. Export it before continuing.");
  const scene = JSON.parse(text);
  if (scene.type !== "excalidraw" || !Array.isArray(scene.elements) || scene.elements.length > 20000 || !scene.appState || typeof scene.appState !== "object" || !scene.files || typeof scene.files !== "object" || Array.isArray(scene.files) || Object.keys(scene.files).length > 128) throw new Error("The saved canvas has an unsupported format or exceeds its item limit.");
  return scene;
}
export function createStore(indexedDB, name = "nook-excalidraw-v1") {
  let opening;
  const open = () => opening ||= new Promise((resolve, reject) => {
    const request = indexedDB.open(name, 1);
    request.onupgradeneeded = () => request.result.createObjectStore("scenes");
    request.onerror = () => reject(request.error);
    request.onblocked = () => reject(new Error("Another canvas window is blocking local storage. Close it and retry."));
    request.onsuccess = () => resolve(request.result);
  });
  const read = async key => {const db=await open();return new Promise((resolve,reject)=>{const r=db.transaction("scenes","readonly").objectStore("scenes").get(key);r.onsuccess=()=>resolve(r.result??null);r.onerror=()=>reject(r.error);});};
  const write = async (key,text) => {const db=await open();await new Promise((resolve,reject)=>{const tx=db.transaction("scenes","readwrite",{durability:"strict"});tx.objectStore("scenes").put(text,key);tx.oncomplete=resolve;tx.onerror=tx.onabort=()=>reject(tx.error||new Error("Local canvas save was interrupted."));});};
  const library = text => {if(typeof text!=="string"||new TextEncoder().encode(text).length>4*1024*1024)throw Error("Canvas library exceeds its 4 MiB save limit.");const items=JSON.parse(text);if(!Array.isArray(items)||items.length>128)throw Error("Canvas library exceeds its 128-item limit or is invalid.");return items;};
  return {
    async load() {
      const text = await read("current");
      return text === null ? null : validateScene(text);
    },
    async save(text) {
      validateScene(text);
      await write("current",text);
    },
    async loadLibrary(){const text=await read("library");return text===null?[]:library(text);},
    async saveLibrary(text){library(text);await write("library",text);},
    async close() { (await open()).close(); },
  };
}
export function createAutosaver(save, notify = () => {}) {
  let pending = null, timer = null, chain = Promise.resolve(), generation = 0;
  const flush = async () => {
    clearTimeout(timer); timer = null;
    if (pending !== null) {
      const item = pending; pending = null;
      chain = chain.catch(() => {}).then(async () => {
        try { await save(item.text); notify("saved"); }
        catch (error) { if (pending === null && generation === item.generation) pending = item; notify("save-error", String(error.message || error)); throw error; }
      });
    }
    await chain;
    if (pending !== null) await flush();
  };
  return {
    schedule(text) {
      pending = { text, generation: ++generation }; clearTimeout(timer); notify("dirty");
      timer = setTimeout(() => flush().catch(() => {}), 350);
    },
    flush,
  };
}
