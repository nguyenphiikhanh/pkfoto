export function httpsOrigin(value, name) {
  const url = URL.parse(value);
  if (!url || url.protocol !== "https:" || value !== url.origin)
    throw new Error(name + " must be an HTTPS origin without a trailing slash");
  return url.origin;
}

export function buildConfig(platform, env) {
  const cdn = httpsOrigin(env.PK_CDN, "PK_CDN");
  httpsOrigin(env.PK_LICENSE_URL, "PK_LICENSE_URL");
  const pubkey = env.PK_PUBLIC_KEY?.trim();
  if (!pubkey || !env.TAURI_SIGNING_PRIVATE_KEY?.trim())
    throw new Error("Missing updater signing keys");
  if (!["win32", "darwin"].includes(platform))
    throw new Error("Build on Windows or macOS");
  const windows = platform === "win32";
  const bundle = { createUpdaterArtifacts: true };
  if (windows) {
    bundle.windows = {
      nsis: {
        installMode: "currentUser",
        installerHooks: "windows/installer-hooks.nsh",
      },
    };
  }
  return {
    bundle,
    plugins: {
      updater: {
        pubkey,
        endpoints: [cdn + (windows ? "/latest.json" : "/latest-macos.json")],
        windows: { installMode: "passive" },
      },
    },
  };
}
