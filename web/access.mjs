const errors = new Set([
  "required",
  "invalid",
  "expired",
  "revoked",
  "bound",
  "unavailable",
  "device",
  "busy",
]);

// Decide how a foreground/resume event should revalidate without disrupting active work.
export function resumeDecision({
  dialogOpen,
  initialized,
  nowMs,
  leaseEndMs,
  lastCheckedMs,
  minIntervalMs = 15_000,
}) {
  if (dialogOpen) return "ignore";
  if (!initialized) return "full";
  if (nowMs >= leaseEndMs) return "expired";
  if (nowMs - lastCheckedMs >= minIntervalMs) return "renew";
  return "ignore";
}

export function access({ language, initialize, busy, onStartup = () => {} }) {
  const $ = (id) => document.getElementById(id);
  const dialog = document.getElementById("notice").closest("dialog"),
    main = document.querySelector("main");
  const { invoke } = window.__TAURI__.core;

  let checking = false,
    initialized = false,
    needsInit = true,
    leaseEnd = 0,
    lastChecked = -Infinity,
    lastWall = Date.now(),
    timer,
    deadline,
    notice,
    action,
    startupPhase = "startupStarting",
    startupPercent = 0,
    splashActive = true,
    detailsForced = false;

  function emitStartup() {
    onStartup({
      visible: splashActive && !detailsForced,
      phaseKey: startupPhase,
      percent: startupPercent,
      done: initialized && !needsInit && !dialog.open,
    });
  }
  function refresh() {
    $("notice").textContent = language()[notice] || "";
    $("action").textContent = language()[action] || "";
    emitStartup();
  }
  function gate(message, next) {
    clearTimeout(timer);
    clearTimeout(deadline);
    notice = message;
    action = next;
    if (message !== "wait") needsInit = true;
    $("device")?.close();
    main.inert = true;
    const needsKey = errors.has(message);
    $("activation").hidden = !needsKey;
    $("action").hidden = !action;
    const useSplash = message === "wait" && !initialized && !detailsForced;
    splashActive = useSplash;
    refresh();
    if (useSplash) {
      if (dialog.open) dialog.close();
    } else {
      if (!dialog.open) dialog.showModal();
      if (needsKey) $("key").focus();
    }
  }
  function failure(error) {
    if (!errors.has(error)) return false;
    gate(error, "retry");
    return true;
  }
  async function check({ key = null, install = false, renew = false } = {}) {
    if (checking) return;
    checking = true;
    clearTimeout(timer);
    try {
      const silent = renew && initialized && !needsInit;
      if (!silent) {
        startupPhase = "startupCheckingUpdate";
        startupPercent = Math.max(startupPercent, 18);
        gate("wait");
      }
      if (await invoke("check_version", { install }))
        return gate("update", "install");
      if (!silent) {
        startupPhase = "startupVerifyingLicense";
        startupPercent = Math.max(startupPercent, 48);
        emitStartup();
      }
      const ttl = await invoke("authorize", { key });
      if (!Number.isFinite(ttl) || ttl <= 0) return gate("expired", "retry");
      const start = performance.now();
      clearTimeout(deadline);
      if (needsInit || !initialized) {
        if (!silent) {
          startupPhase = "startupLoadingPacks";
          startupPercent = Math.max(startupPercent, 76);
          emitStartup();
        }
        const result = await invoke("initialize");
        if (!result) return gate("update", "install");
        initialize(JSON.parse(result));
        initialized = true;
        needsInit = false;
      }
      const now = performance.now();
      const remaining = ttl - (now - start);
      if (remaining <= 0) return gate("expired", "retry");
      leaseEnd = now + remaining;
      lastChecked = now;
      lastWall = Date.now();
      deadline = setTimeout(() => gate("expired", "retry"), remaining);
      startupPhase = "startupReady";
      startupPercent = 100;
      splashActive = false;
      detailsForced = false;
      dialog.close();
      main.inert = busy();
      emitStartup();
      if (remaining > 30000)
        timer = setTimeout(() => check({ renew: true }), remaining - 15000);
    } catch (error) {
      if (!failure(error)) gate("error", "retry");
    } finally {
      checking = false;
    }
  }
  function onResume() {
    const decision = resumeDecision({
      dialogOpen: dialog.open || splashActive,
      initialized: initialized && !needsInit,
      nowMs: performance.now(),
      leaseEndMs: leaseEnd,
      lastCheckedMs: lastChecked,
    });
    if (decision === "expired") {
      gate("expired", "retry");
      check({ renew: false });
    } else if (decision === "renew") {
      check({ renew: true });
    } else if (decision === "full") {
      check({ renew: false });
    }
  }
  function showDetails() {
    detailsForced = true;
    splashActive = false;
    emitStartup();
    if (!dialog.open) dialog.showModal();
  }
  dialog.oncancel = (e) => e.preventDefault();
  $("action").onclick = () => check({ install: action === "install" });
  $("activation").onsubmit = (e) => {
    e.preventDefault();
    const key = $("key").value.trim();
    $("key").value = "";
    if (key) check({ key });
  };
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) onResume();
  });
  window.addEventListener("focus", onResume);
  window.addEventListener("online", () => {
    if (
      dialog.open &&
      action === "retry" &&
      (notice === "unavailable" || notice === "error")
    ) {
      check({ renew: false });
    }
  });
  // Detect system sleep/resume or large clock jumps even when the window stayed visible.
  setInterval(() => {
    const wall = Date.now();
    const jumped = Math.abs(wall - lastWall) > 45_000;
    lastWall = wall;
    if (!dialog.open && initialized && !needsInit) {
      if (performance.now() >= leaseEnd) {
        gate("expired", "retry");
      } else if (jumped) {
        check({ renew: true });
      }
    }
  }, 15_000);
  check();
  return { refresh, failure, showDetails };
}
