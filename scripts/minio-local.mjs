// Local S3 smoke test. Never send credentials or model data to a remote endpoint.
import {createHash,createHmac,randomBytes} from 'node:crypto';
import {readFileSync,writeFileSync,mkdirSync,existsSync,readdirSync} from 'node:fs';
import {resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
process.chdir(fileURLToPath(new URL('../',import.meta.url)));
const env='artifacts/minio.env';
mkdirSync('artifacts',{recursive:true});
if (!existsSync(env)) writeFileSync(env,'MINIO_ROOT_USER=pkfotoLocal\nMINIO_ROOT_PASSWORD='+randomBytes(24).toString('hex')+'\n',{flag:'wx',mode:0o600});
if(process.argv.includes('--init'))process.exit(0);
const [user,secret]=readFileSync(env,'utf8').trim().split(/\r?\n/).map(line=>line.split('=')[1]);
const host='127.0.0.1:19000';
const hash=b=>createHash('sha256').update(b).digest('hex');
const mac=(key,value)=>createHmac('sha256',key).update(value).digest();
async function request(method,path,body=Buffer.alloc(0)){
 const date=new Date().toISOString().replace(/[:-]|\.\d{3}/g,'');
 const day=date.slice(0,8),scope=day+'/us-east-1/s3/aws4_request';
 const digest=hash(body),names='host;x-amz-content-sha256;x-amz-date';
 const canonical=[method,path,'','host:'+host+'\nx-amz-content-sha256:'+digest+'\nx-amz-date:'+date+'\n',names,digest].join('\n');
 const key=scope.split('/').reduce(mac,'AWS4'+secret);
 const sig=mac(key,['AWS4-HMAC-SHA256',date,scope,hash(canonical)].join('\n')).toString('hex');
 const res=await fetch('http://'+host+path,{method,redirect:'error',body:method==='PUT'?body:undefined,headers:{
 'x-amz-date':date,'x-amz-content-sha256':digest,Authorization:'AWS4-HMAC-SHA256 Credential='+user+'/'+scope+', SignedHeaders='+names+', Signature='+sig}});
 if(method==='HEAD'&&res.status===404)return null;
 if(!res.ok)throw Error(method+' '+path+' '+res.status+' '+(await res.text()).slice(0,180));
 return Buffer.from(await res.arrayBuffer());
}
const lk=process.argv.includes('--lk');
const bucket=lk?'/pkfoto-lk-local':'/pkfoto-dev';
if(!await request('HEAD',bucket))await request('PUT',bucket);
const source=resolve(lk?'../LK Magic-WIN/resources/conf/model':'cdn');
const files=readdirSync(source).filter(f=>lk?/^model_\d+$/.test(f):/^[a-f0-9]{64}\.json$/.test(f));
if(!files.length)throw Error('No source assets');
const packs=[];
for(const id of files){
 const body=readFileSync(resolve(source,id)),sha256=hash(body);
 const path=bucket+'/'+(lk?'assets/'+sha256:id);
 await request('PUT',path,body);
 if(hash(await request('GET',path))!==sha256)throw Error(id);
 packs.push({id,sha256,bytes:body.length,path});
}
const manifest=Buffer.from(JSON.stringify({packs},null,2));
await request('PUT',bucket+'/manifest.json',manifest);
if(hash(await request('GET',bucket+'/manifest.json'))!==hash(manifest))throw Error('manifest');
const anon=await fetch('http://'+host+packs[0].path,{redirect:'error'});
if(anon.status!==403)throw Error('Expected private bucket, got '+anon.status);
console.log(bucket,packs.length,packs.reduce((s,p)=>s+p.bytes,0),'bytes verified, anonymous access denied');
