// Read only on demand. A DXGI process budget is not total device capacity.
export function bindHardware(invoke, language, handleFailure) {
  const dialog = document.getElementById("device");
  const stats = document.getElementById("deviceStats");
  const refresh = document.getElementById("refreshDevice");
  let generation = 0;
  const panel = document.getElementById("modelManager");
  const rows = document.getElementById("modelRows");
  const note = document.getElementById("modelNote");
  const install = document.getElementById("installModels");
  let busy = false;
  async function models(download = false,remove = null) {
    if (busy) return;
    busy = true;
    install.disabled = true;
    const t = language();
    if (download) note.textContent = t.packLabels.checking;
    try {
      const result = await invoke("portrait_assets", {install:download,remove});
      if (!result?.rows) return;
      panel.hidden = false;
      rows.replaceChildren();
      let missing = false;
      let disk=0;
      for (const {id,size,status,sha256,diskBytes=0} of result.rows) {
        const line = add("div","",rows);
        line.className = "row";
        add("span", t.modelStates[id]+" · "+(size/1048576).toFixed(2)+" MiB", line);
        const value = add("span",t.modelStates[status],line);
        value.dataset.bytes = size;
        disk+=diskBytes;
        if (sha256) {
          const meta=add("small","SHA-256 "+sha256.slice(0,12)+" · "+(diskBytes/1048576).toFixed(2)+" MiB",line);
          meta.title=sha256;
        }
        if (diskBytes && result.canDownload) {
          const clear=add("button",t.clearModel,line);
          clear.dataset.remove=id;
          clear.onclick=()=>{
            if(busy)return;
            if(clear.textContent===t.confirmModel)return models(false,id);
            clear.textContent=t.confirmModel;
            setTimeout(()=>{clear.textContent=t.clearModel;},4000);
          };
        }
        missing ||= ["missing","partial","corrupt"].includes(status);
      }
      add("small",t.modelDisk+" · "+(disk/1048576).toFixed(2)+" MiB",rows);
      install.textContent=result.rows.some(r=>r.status==="corrupt")?t.repairModels:t.getModels;
      install.hidden = !missing || !result.canDownload;
      note.textContent = missing && !result.canDownload ? t.modelAccess :
        missing && download ? t.modelError : "";
    } catch {
      panel.hidden = false;
      note.textContent = t.modelError;
    } finally {
      busy = false;
      install.disabled = false;
    }
  }
  install.onclick = () => models(true);
  window.__TAURI__.event?.listen("pack-progress", ({payload:p}) => {
    if (p.kind !== "onnx" || !dialog.open) return;
    if (p.stage === "modelsReady") return models();
    const label = rows.querySelector('[data-bytes="'+Number(p.total)+'"]');
    if (label && p.total) label.textContent = language().packLabels[p.stage]+" "+Math.floor(100*p.done/p.total)+"%";
  }).catch(console.error);

  function add(tag, text, parent = stats) {
    const element = document.createElement(tag);
    element.textContent = text;
    parent.append(element);
    return element;
  }

  async function update() {
    const id = ++generation;
    models();
    const t = language();
    const number = new Intl.NumberFormat(document.documentElement.lang);
    const mib = (bytes) =>
      Number.isFinite(bytes)
        ? number.format(Math.floor(bytes / 1048576)) + " MiB"
        : t.unknown;
    function row(list, key, value) {
      add("dt", t[key] || key, list);
      add("dd", value, list);
    }
    const workloadLabels = {
      interactive_preview: t.wlPreview,
      portrait_retouch: t.wlRetouch,
      background_segmentation: t.wlBackground,
      batch_export: t.wlExport,
    };
    const backendLabels = {
      directml: "DirectML",
      cpu: "CPU",
    };
    const kindLabels = {
      discrete: t.gpuDiscrete,
      integrated: t.gpuIntegrated,
      unknown: t.unknown,
    };
    refresh.disabled = true;
    stats.textContent = t.detecting;
    try {
      const info = await invoke("hardware_snapshot");
      if (id !== generation) return;
      stats.replaceChildren();
      const cpu = add("dl", "");
      row(cpu, "threads", info.threads ?? t.unknown);
      row(
        cpu,
        "ram",
        info.memory
          ? mib(info.memory.available) + " / " + mib(info.memory.total)
          : t.unknown,
      );
      for (const gpu of info.adapters || []) {
        const suffix = gpu.kind && kindLabels[gpu.kind] ? ` (${kindLabels[gpu.kind]})` : "";
        add("h4", gpu.name + suffix);
        const list = add("dl", "");
        row(list, "dedicated", mib(gpu.dedicated));
        row(list, "shared", mib(gpu.shared));
        row(list, "headroom", mib(gpu.local?.remaining));
        if (gpu.non_local && Number.isFinite(gpu.non_local.remaining)) {
          row(list, "nonLocalHeadroom", mib(gpu.non_local.remaining));
        }
      }
      if (Array.isArray(info.profiles) && info.profiles.length) {
        add("h4", t.workloadProfiles);
        const list = add("dl", "");
        for (const p of info.profiles) {
          const backend = backendLabels[p.backend] || p.backend;
          const precision = p.precision ? p.precision.toUpperCase() : "";
          const tile = p.tile_size ? `${p.tile_size}px` : t.fullFrame;
          const summary = [
            `${backend} ${precision}`.trim(),
            mib(p.memory_budget_bytes),
            tile,
            `×${p.max_concurrency}`,
          ].join(" · ");
          add("dt", workloadLabels[p.workload] || p.workload, list);
          add("dd", summary, list);
        }
      }
      try {
        const ai = await invoke("ai_runtime_status");
        if (id === generation && ai && typeof ai === "object") {
          add("h4", t.aiRuntime);
          const aiList = add("dl", "");
          row(
            aiList,
            "aiResident",
            mib(ai.current_resident_bytes) + " / " + mib(ai.peak_resident_bytes),
          );
          row(
            aiList,
            "aiHitsLoads",
            `${number.format(ai.cache_hits || 0)} / ${number.format(ai.physical_loads || 0)}`,
          );
          row(
            aiList,
            "aiEvictions",
            `${number.format(ai.evictions || 0)} / ${number.format(ai.reloads || 0)}`,
          );
        }
      } catch {
        // Optional when running with minimal mock IPC.
      }
      add("p", info.adapters?.length ? t.budgetNote : t.noAdapter);
    } catch (error) {
      if (id === generation && !handleFailure(error))
        stats.textContent = t.unknown;
    } finally {
      if (id === generation) refresh.disabled = false;
    }
  }
  document.getElementById("hardware").onclick = () => {
    dialog.showModal();
    update();
  };
  document.getElementById("closeDevice").onclick = () => dialog.close();
  dialog.onclose = () => {
    generation++;
  };
  refresh.onclick = update;
}
