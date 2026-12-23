(async function run(bytes) {
  const emit = message=>window.__TAURI__.event.emit("qa-model",message);
  try {
    const {gpuRetouch,retouchRenderer}=await import(new URL("retouch.mjs",location.href));
    const {applySpatialBuffer,draw,drawAsync,defaults}=await import(new URL("edit.mjs",location.href));
    const img=await createImageBitmap(new Blob([new Uint8Array(bytes)],{type:"image/jpeg"}));
    const settings={skinSmooth:75,sharpen:15};
    // Normalized region measured by examples/face.rs on sample.jpg.
    const face={x:.41991,y:.071524,w:.242617,h:.279142};
    for(const [w,h,n,mask] of [[1200,1500,9,face],[4000,6000,3,face],[2111,2077,2,null]]) {
      const c=document.createElement("canvas");
      c.width=w;c.height=h;
      const ctx=c.getContext("2d",{willReadFrequently:true});
      ctx.drawImage(img,0,0,w,h);
      const input=ctx.getImageData(0,0,w,h).data;
      c.width=0;
      const cpu=input.slice(),gpu=input.slice();
      const times=[[],[]];
      for(let i=0;i<=n;i++){
        const split=mask?0:177;
        cpu.set(input);gpu.set(input);
        let t=performance.now();
        if(!gpuRetouch(gpu,w,h,settings,mask,split)) throw Error("WebGL unavailable");
        const elapsed=performance.now()-t;
        if(i===0) await emit(retouchRenderer()+" first "+elapsed);
        t=performance.now();
        applySpatialBuffer(cpu,w,h,settings,mask,split);
        if(i){times[0].push(performance.now()-t);times[1].push(elapsed);}
      }
      let max=0,diff=0,changed=0,total=0;
      for(let i=0;i<gpu.length;i++){
        const d=Math.abs(cpu[i]-gpu[i]);
        max=Math.max(max,d);
        if(d>1)diff++;
        if(gpu[i]!==input[i])changed++;
        total+=d;
      }
      await emit(JSON.stringify({w,h,times,max,diff,changed,mae:total/gpu.length}));
      if(!changed || diff>gpu.length*.00001) throw Error("parity");
    }
    const sample=document.createElement("canvas");
    sample.width=512;sample.height=640;
    const ctx=sample.getContext("2d",{willReadFrequently:true});
    ctx.drawImage(img,0,0,512,640);
    const frame=ctx.getImageData(0,0,512,640).data;
    const [detected]=await window.__TAURI__.core.invoke("ai_detect_faces",frame.buffer,{
      headers:{"x-width":"512","x-height":"640"}
    });
    if(detected?.landmarks?.length!==106)throw Error("missing landmarks");
    const source=new Image();
    source.src=URL.createObjectURL(new Blob([new Uint8Array(bytes)],{type:"image/jpeg"}));
    await source.decode();
    URL.revokeObjectURL(source.src);
    const params={...defaults(),...settings,mask:detected};
    const a=document.createElement("canvas"),b=document.createElement("canvas");
    draw(a,source,params,{},1500);
    await drawAsync(b,source,params,{}, {max:1500});
    const read=c=>c.getContext("2d").getImageData(0,0,c.width,c.height).data;
    const preview=read(a),output=read(b);
    if(!preview.every((v,i)=>v===output[i]) || retouchRenderer()==="CPU") throw Error("preview mismatch");
    await emit("106 points, matching preview and asynchronous render "+a.width+"x"+a.height);
    await emit("PASS retouch");
  } catch(e){await emit("FAIL "+e.message);}
})
