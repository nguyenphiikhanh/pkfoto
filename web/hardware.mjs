// Read only on demand. A DXGI process budget is not total device capacity.
export function bindHardware(invoke, language, handleFailure) {
  const dialog = document.getElementById("device");
  const stats = document.getElementById("deviceStats");
  const refresh = document.getElementById("refreshDevice");
  let generation = 0;

  function add(tag, text, parent = stats) {
    const element = document.createElement(tag);
    element.textContent = text;
    parent.append(element);
    return element;
  }

  async function update() {
    const id = ++generation;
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
