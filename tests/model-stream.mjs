import worker from "../worker/index.mjs";
import {readFileSync} from "node:fs";
import {createServer} from "node:http";
import {createHash} from "node:crypto";
import {spawn} from "node:child_process";
import {once} from "node:events";
import assert from "node:assert/strict";

const manifest=JSON.parse(readFileSync("worker/manifest.json"));
const objects=new Map(), requests=[];
manifest.models={};
for(const id of ["face","landmark","matting","parsing"]){
  const body=readFileSync("artifacts/ai/"+id+".onnx");
  const sha256=createHash("sha256").update(body).digest("hex");
  manifest.models[id]={sha256,bytes:body.length};
  objects.set("pkfoto/"+sha256+".onnx",body);
}
let active=0,peak=0;
const PACKS={async get(key,opts){
  if(key==="pkfoto/manifest.json")return {json:async()=>manifest};
  const body=objects.get(key);
  if(!body)return null;
  requests.push(key);
  peak=Math.max(peak,++active);
  await new Promise(resolve=>setTimeout(resolve,300));
  active--;
  return {body:body.subarray(opts?.range?.offset??0),size:body.length,httpEtag:"fixture"};
}};
const server=createServer(async(req,res)=>{
  const reply=await worker.fetch(new Request("http://localhost"+req.url,{headers:req.headers}),{PACKS});
  res.writeHead(reply.status,Object.fromEntries(reply.headers));
  res.end(Buffer.from(await reply.arrayBuffer()));
});
server.listen(0,"127.0.0.1");
await once(server,"listening");
try{
  const child=spawn("cargo",["test","--locked","--offline","--manifest-path","src-tauri/Cargo.toml","--lib","local_model_stream","--","--ignored","--nocapture"],{
    env:{...process.env,PK_TEST_LOOPBACK_PORT:String(server.address().port)},stdio:"inherit"
  });
  assert.equal((await once(child,"exit"))[0],0);
  assert.deepEqual(requests.sort(),[...objects.keys()].sort());
  assert.equal(peak,2);
  console.log("Peak simultaneous downloads:",peak);
  console.log("PASS one fetch per model, local Worker fixture and DirectML");
}finally{server.close();}
