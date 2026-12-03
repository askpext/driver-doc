import { build } from "esbuild";
import { readdir, readFile, writeFile, mkdir, cp, rm, rename } from "node:fs/promises";
import path from "node:path";
import { gzipSync } from "node:zlib";
import { createHash } from "node:crypto";
import { fileURLToPath } from "node:url";
const root = path.dirname(fileURLToPath(import.meta.url));
const out = path.join(root, "dist");
if(path.dirname(path.resolve(out))!==path.resolve(root))throw Error("Unexpected intermediate directory");
await rm(out, { recursive: true, force: true }); await mkdir(out, { recursive: true });
const result=await build({ entryPoints: [path.join(root,"app.jsx")], outdir: out, bundle: true, splitting: true, format: "esm", conditions:["production","browser"], minify: true, sourcemap: false, target: "chrome120", entryNames: "app", chunkNames: "chunks/[name]-[hash]", assetNames: "assets/[name]-[hash]", loader: { ".woff2": "file", ".woff": "file", ".ttf": "file", ".svg": "file", ".png": "file" }, alias:{"@excalidraw/mermaid-to-excalidraw":path.join(root,"no-mermaid.mjs")}, define: { "process.env.NODE_ENV": '"production"', "process.env.IS_PREACT": "false" }, metafile:true, logLevel: "warning" });
if(Object.keys(result.metafile.inputs).some(p=>/node_modules\/(mermaid|lodash-es|chevrotain|langium)\//.test(p.replaceAll("\\","/"))))throw Error("Optional diagram parser dependencies unexpectedly entered the canvas bundle");
const fonts=path.join(root,"node_modules/@excalidraw/excalidraw/dist/prod/fonts");
await cp(fonts,path.join(out,"fonts"),{recursive:true});
const packages=new Set();
for(const input of Object.keys(result.metafile.inputs)){
  if(!input.replaceAll("\\","/").includes("node_modules/"))continue;
  let dir=path.dirname(path.resolve(input));
  while(dir!==path.dirname(dir)){
    try{const pkg=JSON.parse(await readFile(path.join(dir,"package.json"),"utf8"));if(pkg.name){packages.add(dir);break;}}catch{}
    dir=path.dirname(dir);
  }
}
const notices=["Nook offline Excalidraw 0.18.1 — third-party notices\nFonts and libraries retain their original licenses. Optional Mermaid/AI conversion is not bundled.\n"];
for(const dir of [...packages].sort()){
  const pkg=JSON.parse(await readFile(path.join(dir,"package.json"),"utf8"));
  notices.push(`\n${pkg.name} ${pkg.version}\nLicense: ${JSON.stringify(pkg.license||"See bundled code notices")}\n`);
  for(const file of (await readdir(dir)).filter(n=>/^(license|licence|copying|notice)(\.|$)/i.test(n)).sort())try{notices.push(await readFile(path.join(dir,file),"utf8"));}catch{}
}
const attribution=path.join(root,"../../assets/excalidraw");
notices.push(await readFile(path.join(attribution,"EXCALIDRAW-LICENSE.txt"),"utf8"));
for(const file of (await readdir(path.join(attribution,"fonts"))).filter(n=>n.endsWith(".txt")).sort())notices.push(`\n${file}\n${await readFile(path.join(attribution,"fonts",file),"utf8")}`);
const noticeText=notices.join("\n").split(/\r?\n/).map(line=>line.trimEnd()).join("\n")+"\n";
await writeFile(path.join(attribution,"THIRD_PARTY_NOTICES.txt"),noticeText);
await writeFile(path.join(out,"licenses.txt"),noticeText);
await writeFile(path.join(out,"index.html"),`<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Nook canvas</title><link rel="stylesheet" href="/app.css"><script>window.EXCALIDRAW_ASSET_PATH="/";</script></head><body><div id="root"></div><script type="module" src="/app.js"></script></body></html>`);
const files=[];
async function walk(dir,prefix=""){for(const e of (await readdir(dir,{withFileTypes:true})).sort((a,b)=>a.name<b.name?-1:a.name>b.name?1:0)){const rel=`${prefix}/${e.name}`;if(e.isDirectory())await walk(path.join(dir,e.name),rel);else files.push([rel,await readFile(path.join(dir,e.name))]);}}
await walk(out);
let offset=0;const manifest={},bodies=[],seen=new Map();
for(const [name,bytes]of files){const hash=createHash("sha256").update(bytes).digest("hex");if(seen.has(hash)){manifest[name]=seen.get(hash);continue;}const compressed=gzipSync(bytes,{level:9});manifest[name]=[offset,compressed.length];seen.set(hash,manifest[name]);bodies.push(compressed);offset+=compressed.length;}
const index=Buffer.from(JSON.stringify(manifest));const header=Buffer.alloc(12);header.write("NOOKDRAW");header.writeUInt32LE(index.length,8);
const bundle=Buffer.concat([header,index,...bodies]);
await mkdir(path.join(root,"../../assets/excalidraw"),{recursive:true});
const temporary=path.join(attribution,`.editor-${process.pid}.bundle.tmp`);
try{await writeFile(temporary,bundle,{flag:"wx"});await rename(temporary,path.join(attribution,"editor.bundle"));}
finally{await rm(temporary,{force:true});}
console.log(`${files.length} offline assets, ${(bundle.length/1048576).toFixed(2)} MiB embedded bundle`);
// Only editor.bundle is consumed by Nook and the browser smoke test.
if(path.dirname(path.resolve(out))!==path.resolve(root))throw Error("Unexpected intermediate directory");
await rm(out,{recursive:true,force:true});
