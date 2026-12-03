import { chromium } from "playwright-core";
import { createServer } from "node:http";
import { readFile, mkdir, access } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";
import assert from "node:assert/strict";
const root=path.dirname(fileURLToPath(import.meta.url));
const bytes=await readFile(path.join(root,"../../assets/excalidraw/editor.bundle"));
const length=bytes.readUInt32LE(8), index=JSON.parse(bytes.subarray(12,12+length));
const server=createServer((req,res)=>{
  const file=new URL(req.url,"http://localhost").pathname, entry=index[file];
  if(!entry){res.writeHead(404).end();return;}
  const type=file.endsWith(".html")?"text/html":file.endsWith(".js")?"text/javascript":file.endsWith(".css")?"text/css":file.endsWith(".woff2")?"font/woff2":"application/octet-stream";
  res.writeHead(200,{"Content-Type":type,"Content-Encoding":"gzip","Content-Security-Policy":"default-src 'none'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; worker-src 'self' blob:; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'"});
  res.end(bytes.subarray(12+length+entry[0],12+length+entry[0]+entry[1]));
});
await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
let executablePath=process.env.NOOK_BROWSER;
if(!executablePath){for(const candidate of ["C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe","C:/Program Files/Google/Chrome/Application/chrome.exe"]){try{await access(candidate);executablePath=candidate;break;}catch{}}}
if(!executablePath)throw Error("Set NOOK_BROWSER to a Chromium-based browser executable for this optional test.");
let browser;
try{
  browser=await chromium.launch({executablePath,headless:true,args:["--disable-gpu"]});
  const context=await browser.newContext({viewport:{width:1180,height:760}});
  const page=await context.newPage(),errors=[];
  page.on("pageerror",e=>errors.push(e.message));
  await page.addInitScript(()=>{window.__nookMessages=[];window.ipc={postMessage:s=>window.__nookMessages.push(JSON.parse(s))};});
  await page.goto(`http://127.0.0.1:${server.address().port}/index.html`);
  await page.getByTestId("toolbar-rectangle").waitFor({timeout:30000});
  await page.getByTestId("toolbar-rectangle").check({force:true});
  await page.mouse.move(380,260);await page.mouse.down();await page.mouse.move(650,440,{steps:12});await page.mouse.up();
  await page.evaluate(()=>window.nookFlush());
  const saved=()=>page.evaluate(()=>new Promise((resolve,reject)=>{const r=indexedDB.open("nook-excalidraw-v1",1);r.onsuccess=()=>{const d=r.result,q=d.transaction("scenes").objectStore("scenes").get("current");q.onsuccess=()=>{resolve(JSON.parse(q.result));d.close();};q.onerror=()=>reject(q.error);};r.onerror=()=>reject(r.error);}));
  assert.equal((await saved()).elements.filter(e=>e.type==="rectangle"&&!e.isDeleted).length,1);
  await page.reload();await page.getByTestId("toolbar-rectangle").waitFor();
  assert.equal((await saved()).elements.filter(e=>e.type==="rectangle"&&!e.isDeleted).length,1);
  assert.deepEqual(errors,[]);
  await page.getByTestId("main-menu-trigger").click({timeout:5000});
  const downloading=page.waitForEvent("download");
  await page.getByText("Save drawing",{exact:true}).click();
  const download=await downloading;
  assert.ok(download.suggestedFilename().endsWith(".excalidraw"));
  assert.equal(JSON.parse(await readFile(await download.path(),"utf8")).elements.filter(e=>e.type==="rectangle"&&!e.isDeleted).length,1);
  await mkdir(path.join(root,"../../artifacts"),{recursive:true});
  await page.screenshot({path:path.join(root,"../../artifacts/excalidraw-browser.png")});
  console.log("Passed: offline bundle, real canvas drawing, local commit, reload, scene export, and clean page runtime.");
}finally{await browser?.close();await new Promise(resolve=>server.close(resolve));}
