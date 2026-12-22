const $ = (id) => document.getElementById(id);
const dialog = document.getElementById("notice").closest("dialog"),
  main = document.querySelector("main");
const { invoke } = window.__TAURI__.core;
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

export function access({ language, initialize, busy }) {
  let checking = false,
    timer,
    deadline,
    notice,
    action;

  function refresh() {
    $("notice").textContent = language()[notice] || "";
    $("action").textContent = language()[action] || "";
  }
  function gate(message, next) {
    clearTimeout(timer);
    clearTimeout(deadline);
    notice = message;
    action = next;
    $("device").close();
    main.inert = true;
    const needsKey = errors.has(message);
    $("activation").hidden = !needsKey;
    $("action").hidden = !action;
    refresh();
    if (!dialog.open) dialog.showModal();
    if (needsKey) $("key").focus();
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
      if (!renew) gate("wait");
      if (await invoke("check_version", { install }))
        return gate("update", "install");
      const ttl = await invoke("authorize", { key });
      if (!Number.isFinite(ttl) || ttl <= 0) return gate("expired", "retry");
      const start = performance.now();
      clearTimeout(deadline);
      if (!renew) {
        const result = await invoke("initialize");
        if (!result) return gate("update", "install");
        initialize(JSON.parse(result));
      }
      const remaining = ttl - (performance.now() - start);
      if (remaining <= 0) return gate("expired", "retry");
      deadline = setTimeout(() => gate("expired", "retry"), remaining);
      dialog.close();
      main.inert = busy();
      if (remaining > 30000)
        timer = setTimeout(() => check({ renew: true }), remaining - 15000);
    } catch (error) {
      if (!failure(error)) gate("error", "retry");
    } finally {
      checking = false;
    }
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
    if (!document.hidden && !dialog.open) check();
  });
  check();
  return { refresh, failure };
}
