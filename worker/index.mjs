const manifestKey = "pkfoto/manifest.json";
const missing = () => new Response(null, {status:404});
const modelIds = ["face", "landmark", "matting", "parsing"];
export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname.slice(1);
    if (path !== manifestKey && !/^pkfoto\/[a-f0-9]{64}\.(json|zip|onnx)$/.test(path)) return missing();
    if (!["GET","HEAD"].includes(request.method))
      return new Response(null,{status:405,headers:{Allow:"GET, HEAD"}});
    const meta = await env.PACKS.get(manifestKey);
    if (!meta) return missing();
    const manifest = await meta.json();
    const head = request.method === "HEAD";
    if (path === manifestKey) return new Response(head ? null : JSON.stringify(manifest), {
      headers:{"Content-Type":"application/json","Cache-Control":"no-store"}
    });
    const zip = path.endsWith(".zip");
    const model = path.endsWith(".onnx");
    const pack = model ? modelIds.map(id=>manifest.models?.[id]).find(p=>p && path==="pkfoto/"+p.sha256+".onnx") :
      zip ? manifest.runtime : manifest.colors;
    if (!pack || path !== "pkfoto/"+pack.sha256+(model?".onnx":zip?".zip":".json")) return missing();
    const range = head ? null : request.headers.get("Range");
    const start = range ? Number(/^bytes=(\d+)-$/.exec(range)?.[1]) : 0;
    if (!Number.isSafeInteger(start) || start >= pack.bytes)
      return new Response(null,{status:416,headers:{"Content-Range":"bytes */"+pack.bytes}});
    const obj = head ? await env.PACKS.head(path) :
      await env.PACKS.get(path, range ? {range:{offset:start}} : {});
    if (!obj || obj.size !== pack.bytes) return missing();
    return new Response(obj.body ?? null,{status:range ? 206 : 200,headers:{
      "Content-Type":model?"application/octet-stream":zip?"application/zip":"application/json",
      "Content-Length":String(obj.size-start),
      "Accept-Ranges":"bytes",
      ...(range ? {"Content-Range":"bytes "+start+"-"+(obj.size-1)+"/"+obj.size} : {}),
      "Cache-Control":"public, max-age=31536000, immutable, no-transform",
      "X-Content-Type-Options":"nosniff",
      ETag:obj.httpEtag
    }});
  }
};
