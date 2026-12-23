const models = new Map([
  ["34cd7e60aeff28744c657de7a3dc64e872d506741de66987f3426f2b79f88017", ["face",1270727]],
  ["8bbb907faeba5f2ac14c4ed4f9d64cd061c3eea3c1ee12b19e1780fcf4451425", ["landmark",5775014]],
  ["07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9", ["matting",25888640]],
  ["506b4c6e514a348980a49fd3f19d53ce3807dac57fedac127e917165fac0e928", ["parsing",52588603]]
]);
export default {
  async fetch(request, env) {
    const fail = status => new Response(null,{status,headers:{"Cache-Control":"no-store"}});
    const hash = /^\/pkfoto\/([a-f0-9]{64})\.onnx$/.exec(new URL(request.url).pathname)?.[1];
    if (!models.has(hash)) return fail(404);
    if (!["GET","HEAD"].includes(request.method)) return fail(405);
    if (!env.MODEL_TOKEN) return fail(403);
    const encoder = new TextEncoder();
    const token = encoder.encode("Bearer "+env.MODEL_TOKEN);
    const auth = encoder.encode(request.headers.get("Authorization") || "");
    if (token.length !== auth.length || !crypto.subtle.timingSafeEqual(token,auth)) return fail(403);
    const [id,size] = models.get(hash);
    const key = "onnx/"+hash+"/"+id+".onnx";
    const head = request.method === "HEAD";
    const range = !head && request.headers.get("Range");
    const offset = range ? Number(/^bytes=(\d+)-$/.exec(range)?.[1]) : 0;
    if (!Number.isSafeInteger(offset) || offset >= size)
      return new Response(null,{status:416,headers:{"Content-Range":"bytes */"+size}});
    const obj = head ? await env.WEIGHTS.head(key) :
      await env.WEIGHTS.get(key,range ? {range:{offset}} : {});
    if (obj?.size !== size) return fail(404);
    return new Response(head ? null : obj.body,{status:range?206:200,headers:{
      "Content-Type":"application/octet-stream","Content-Length":String(size-offset),
      "Cache-Control":"private, no-store, no-transform","Accept-Ranges":"bytes",
      ...(range?{"Content-Range":"bytes "+offset+"-"+(size-1)+"/"+size}:{})
    }});
  }
};
