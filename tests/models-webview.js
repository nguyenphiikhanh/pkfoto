(async () => {
  const $ = id => document.getElementById(id);
  const wait = async (predicate, stage) => {
    const until = Date.now()+90000;
    while (!predicate()) {
      if (Date.now()>until) throw Error(stage);
      await new Promise(resolve=>setTimeout(resolve,80));
    }
  };
  const emit = message => window.__TAURI__.event.emit("qa-model",message);
  try {
    await wait(()=>!document.querySelector("main").inert && $("hardware").onclick && !$("notice").closest("dialog").open,"startup");
    const seen = new Set();
    await window.__TAURI__.event.listen("pack-progress",({payload:p})=>{
      if (p.kind==="onnx" && p.stage==="loading") seen.add(p.total);
    });
    $("hardware").click();
    const button=$("installModels");
    await wait(()=>$("device").open && $("modelRows").querySelectorAll("[data-bytes]").length===4 && !button.disabled,"open");
    await emit($("modelRows").innerText);
    const cold= !button.hidden;
    if(cold) {
      if (!button.getClientRects().length) throw Error("button invisible");
      button.click();
      await wait(()=>!button.disabled,"download");
      if (!button.hidden || seen.size!==4) throw Error("download incomplete: "+$("modelNote").textContent);
    }
    if(cold){
      const clear=$("modelRows").querySelector('[data-remove="face"]');
      clear.click(); clear.click();
      await wait(()=>!button.disabled && !button.hidden,"remove");
      const after=await window.__TAURI__.core.invoke("portrait_assets",{install:false});
      if(after.rows[0].status!=="missing" || after.rows.slice(1).some(r=>r.status!=="cached"))throw Error("scope");
      seen.clear();
      button.click();
      await wait(()=>!button.disabled && button.hidden,"restore");
      if(seen.size!==1 || !seen.has(1270727))throw Error("unexpected download");
      await emit("verified selective restore");
    }
    $("refreshDevice").click();
    await wait(()=>!button.disabled,"refresh");
    const state=await window.__TAURI__.core.invoke("portrait_assets",{install:false});
    if (!state.rows.every(row=>row.status==="cached")) throw Error("unverified cache");
    await emit($("modelRows").innerText);
    await emit(cold?"PASS cold":"PASS warm");
  } catch(e) {await emit("FAIL "+e.message);}
})();
