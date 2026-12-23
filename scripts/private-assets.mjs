import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { mkdir, readdir, stat, writeFile, copyFile, rm, mkdtemp } from "node:fs/promises";
import { join } from "node:path";
import { readFile, rename } from "node:fs/promises";
import { constants } from "node:fs";
import assert from "node:assert/strict";

const exec = promisify(execFile);
const bucket = "pkfoto-models-private";
const wrangler = process.env.WRANGLER_JS;
assert(wrangler, "Set WRANGLER_JS to wrangler/bin/wrangler.js");
const root = "artifacts/private";
await mkdir(root, {recursive:true});
const tmp = await mkdtemp(root + "/job-");
const pins = {
  "face.onnx":"34cd7e60aeff28744c657de7a3dc64e872d506741de66987f3426f2b79f88017",
  "landmark.onnx":"8bbb907faeba5f2ac14c4ed4f9d64cd061c3eea3c1ee12b19e1780fcf4451425",
  "matting.onnx":"07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9",
  "parsing.onnx":"506b4c6e514a348980a49fd3f19d53ce3807dac57fedac127e917165fac0e928"
};
async function digest(path) {
  const hash = createHash("sha256");
  for await (const data of createReadStream(path)) hash.update(data);
  return hash.digest("hex");
}
async function transfer(action, key, path) {
  for (let i=1; ; i++) {
    try {
      await exec(process.execPath,[wrangler,"r2","object",action,key,"--remote","--file",path],{timeout:240000});
      return;
    } catch (err) {
      if (i===3) throw err;
      console.warn("Retry",action,key);
      await new Promise(resolve=>setTimeout(resolve,i*3000));
    }
  }
}
const models = Object.entries(pins).map(([name,sha256])=>({
  name,sha256,key:"onnx/"+sha256+"/"+name
}));
async function verify(bucketName,item) {
  const path = join(tmp,item.sha256);
  await transfer("get",bucketName+"/"+item.key,path);
  assert.equal(await digest(path), item.sha256,item.key);
  console.log("Verified",item.key);
  return path;
}
async function backup() {
  for (const args of [["dev-url","get","Public access via the r2.dev URL is disabled"],["domain","list","There are no custom domains"]]) {
    const {stdout}=await exec(process.execPath,[wrangler,"r2","bucket",args[0],args[1],bucket]);
    assert(stdout.includes(args[2]),"Check bucket privacy");
  }
  const dir="../LK Magic-WIN/resources/conf/model";
  const names=(await readdir(dir)).sort();
  assert.equal(names.length,94);
  const groups=[];
  let total=0;
  for (const name of names) {
    assert.match(name,/^model_\d+$/);
    const path=join(dir,name);
    const size=(await stat(path)).size;
    if (!groups.length || total+size>110000000) {
      groups.push([]);
      total=0;
    }
    groups.at(-1).push({name,size,sha256:await digest(path)});
    total+=size;
  }
  async function upload(item,path) {
    assert.equal(await digest(path),item.sha256);
    await transfer("put",bucket+"/"+item.key,path);
    await rm(await verify(bucket,item));
  }
  const queue=[...models,...groups];
  const archives=[];
  async function worker() {
    while(queue.length) {
      const item=queue.shift();
      if (!Array.isArray(item)) {
        await upload(item,join("artifacts/ai",item.name));
        continue;
      }
      const path=join(tmp,item[0].name+".tar");
      await exec("tar.exe",["-cf",path,"-C",dir,...item.map(f=>f.name)]);
      const sha256=await digest(path);
      const archive={key:"lk-magic/"+sha256+".tar",sha256,files:item};
      await upload(archive,path);
      await rm(path);
      archives.push(archive);
    }
  }
  const results=await Promise.allSettled(Array.from({length:4},worker));
  for(const r of results) if(r.status==="rejected") throw r.reason;
  archives.sort((a,b)=>a.key.localeCompare(b.key));
  const index=root+"/inventory.json";
  await writeFile(index,JSON.stringify({models,archives},null,2));
  const sha256=await digest(index);
  await upload({key:"inventory/"+sha256+".json",sha256},index);
}
switch(process.argv[2]) {
  case "restore-lk": {
    const sha256=process.argv[3];
    assert.match(sha256,/^[a-f0-9]{64}$/);
    const index=await verify(bucket,{sha256,key:"inventory/"+sha256+".json"});
    const {archives}=JSON.parse(await readFile(index,"utf8"));
    const output=join(tmp,"models");
    await mkdir(output);
    const seen=new Set();
    for(const archive of archives) {
      assert.match(archive.sha256,/^[a-f0-9]{64}$/);
      assert.equal(archive.key,"lk-magic/"+archive.sha256+".tar");
      for(const f of archive.files) {
        assert.match(f.name,/^model_\d+$/);
        assert(!seen.has(f.name));
        seen.add(f.name);
      }
    }
    assert.equal(seen.size,94);
    async function extract(archive) {
      const path=await verify(bucket,archive);
      await exec("tar.exe",["-xf",path,"-C",output,...archive.files.map(f=>f.name)]);
      for(const f of archive.files) assert.equal(await digest(join(output,f.name)),f.sha256,f.name);
      await rm(path);
    }
    for(let i=0;i<archives.length;i+=4) {
      await Promise.all(archives.slice(i,i+4).map(extract));
    }
    const dest=join(root,"restored-"+sha256);
    await rename(output,dest);
    console.log("Verified 94 files in",dest);
    break;
  }
  case "backup": await backup(); break;
  case "restore":
    await mkdir("artifacts/ai",{recursive:true});
    for(const m of models) {
      const path=await verify(bucket,m);
      const dest=join("artifacts/ai",m.name);
      try { await copyFile(path,dest,constants.COPYFILE_EXCL); }
      catch(e) { if(e.code!=="EEXIST") throw e; assert.equal(await digest(dest),m.sha256); }
      await rm(path);
    }
    break;
  case "runtime": {
    const sha256=await digest("artifacts/pkfoto-runtime.zip");
    await rm(await verify("pkfoto-staging",{sha256,key:"pkfoto/"+sha256+".zip"}));
    break;
  }
  default: throw Error("Choose backup, restore, restore-lk <inventory SHA256> or runtime");
}
await rm(tmp,{recursive:true});
