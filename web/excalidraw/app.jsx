import React, { useState } from "react";
import { createRoot } from "react-dom/client";
import { Excalidraw, MainMenu, serializeAsJSON, getSceneVersion } from "@excalidraw/excalidraw";
import "@excalidraw/excalidraw/index.css";
import "./style.css";
import { createStore, createAutosaver } from "./persistence.mjs";

let lastStatus;
const post = (type, message = "") => {
  if ((type === "dirty" || type === "saved") && type === lastStatus) return;
  lastStatus = type;
  window.ipc?.postMessage(JSON.stringify({ type, message }));
};
const store = createStore(window.indexedDB);
const initial = Promise.all([store.load(),store.loadLibrary()]).then(([scene,libraryItems])=>({scene,libraryItems}));
let api, lastKey = "", closing = false;
const dirty=new Set();
const notify=(domain)=>(type,message)=>{if(type==="dirty")dirty.add(domain);if(type==="saved")dirty.delete(domain);if(type==="save-error")post(type,message);else post(dirty.size?"dirty":"saved");};
const saver = createAutosaver(text => store.save(text), notify("scene"));
const librarySaver=createAutosaver(text=>store.saveLibrary(text),notify("library"));
function capture() {
  if (api) saver.schedule(serializeAsJSON(api.getSceneElementsIncludingDeleted(), api.getAppState(), api.getFiles(), "local"));
}
function downloadScene(){
  if(!api)return;
  const url=URL.createObjectURL(new Blob([serializeAsJSON(api.getSceneElementsIncludingDeleted(),api.getAppState(),api.getFiles(),"local")],{type:"application/json"}));
  const a=document.createElement("a");a.href=url;a.download=`Nook canvas-${new Date().toISOString().replaceAll(":","-")}.excalidraw`;a.click();setTimeout(()=>URL.revokeObjectURL(url),2000);
}
window.nookFlush = async () => {
  if (closing) return;
  window.__nookCloseRequested = false;
  closing = true;
  try { await initial; capture(); await Promise.all([saver.flush(),librarySaver.flush()]); post("close-ready"); }
  catch (error) { post("save-error", String(error.message || error)); }
  finally { closing = false; }
};
function App({ scene,libraryItems }) {
  const [error, setError] = useState("");
  const [credits,setCredits]=useState(null);
  return <><Excalidraw
    name="Nook canvas"
    theme="dark"
    aiEnabled={false}
    initialData={{...(scene || { elements: [], appState: { viewBackgroundColor: "#11191c",currentItemStrokeColor:"#f1e8dc" }, files: {} }),libraryItems}}
    onLibraryChange={items=>librarySaver.schedule(JSON.stringify(items))}
    excalidrawAPI={value => { api = value; post("ready"); if (window.__nookCloseRequested) window.nookFlush(); }}
    onChange={(elements, appState, files) => {
      // Pointer hover and selection changes must not serialize or write the whole board.
      const key = [getSceneVersion(elements), appState.scrollX, appState.scrollY, appState.zoom.value, appState.viewBackgroundColor, Object.keys(files).length].join(":");
      if (key === lastKey || closing) return;
      lastKey = key;
      try { saver.schedule(serializeAsJSON(elements, appState, files, "local")); setError(""); }
      catch (e) { setError(String(e.message || e)); post("save-error", String(e.message || e)); }
    }}
    UIOptions={{ canvasActions: { changeViewBackgroundColor: true, toggleTheme: false } }}
  ><MainMenu>
    <MainMenu.DefaultItems.LoadScene />
    <MainMenu.Item onSelect={downloadScene}>Save drawing</MainMenu.Item>
    <MainMenu.DefaultItems.SaveAsImage />
    <MainMenu.DefaultItems.ClearCanvas />
    <MainMenu.Separator />
    <MainMenu.DefaultItems.ChangeCanvasBackground />
    <MainMenu.Separator />
    <MainMenu.Item onSelect={()=>fetch("/licenses.txt").then(r=>r.text()).then(setCredits).catch(e=>setError(String(e)))}>About / licenses</MainMenu.Item>
  </MainMenu></Excalidraw>{error && <div className="nook-error" role="alert">{error}</div>}{credits!==null&&<div className="nook-credits" role="dialog" aria-label="Excalidraw licenses" onKeyDown={e=>{if(e.key==="Escape"){e.stopPropagation();setCredits(null);}}}><button autoFocus onClick={()=>setCredits(null)}>Close</button><pre>{credits}</pre></div>}</>;
}
initial.then(data => createRoot(document.getElementById("root")).render(<App {...data} />)).catch(error => {
  document.getElementById("root").textContent = `Your saved canvas could not be opened. Its original data is kept. ${error.message || error}`;
  post("save-error", String(error.message || error));
});
