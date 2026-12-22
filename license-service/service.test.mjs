import { generateKeyPairSync, randomBytes, sign } from "node:crypto";
import { strict as assert } from "node:assert";
import { test } from "node:test";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { mkdtempSync, rmSync } from "node:fs";
import { Worker } from "node:worker_threads";
import { once } from "node:events";
import { openStore } from "./store.mjs";
import { createLicenseServer } from "./http.mjs";

const secret = randomBytes(32).toString("hex");
const DAY = 86_400_000;

// Windows requires SQLite handles to close before directory removal.
function temporaryStores(t, prefix) {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  const stores = [];
  t.after(() => {
    for (const store of stores.reverse()) store.close();
    rmSync(dir, { recursive: true, force: true });
  });
  return { dir, open(...args) {
    const store = openStore(...args);
    stores.push(store);
    return store;
  } };
}

function fixture(t, path = ":memory:", open = openStore) {
  let time = Date.UTC(2026, 0, 1);
  const store = open(path, secret, () => time);
  if (open === openStore) t.after(store.close);
  return {
    ...store,
    advance(ms) {
      time += ms;
    },
  };
}

function machine() {
  const { publicKey, privateKey } = generateKeyPairSync("ec", {
    namedCurve: "prime256v1",
  });
  const { x, y } = publicKey.export({ format: "jwk" });
  const device = Buffer.concat(
    [x, y].map((v) => Buffer.from(v, "base64url")),
  ).toString("base64url");
  return {
    device,
    proof({ nonce }) {
      const signature = sign(
        "sha256",
        Buffer.from("PK-Foto license v1\n" + nonce),
        { key: privateKey, dsaEncoding: "ieee-p1363" },
      );
      return { nonce, signature: signature.toString("base64url") };
    },
  };
}

function activate(store, client, fields) {
  const challenge = store.challenge({ ...fields, device: client.device });
  if (challenge.error) return challenge;
  return store.finish(client.proof(challenge));
}

test("rejects malformed input, nonexistent keys and activation by ID alone", (t) => {
  const db = fixture(t);
  const c = machine(),
    { id, key } = db.issue(7);
  assert.match(key, /^PKF-([0-9A-Z]{5}-){4}[0-9A-Z]{6}$/);
  for (const input of [
    {},
    { id },
    { key: "" },
    { key: "PKF-" + "0".repeat(26) },
  ])
    assert.equal(activate(db, c, input).error, "invalid");
  assert.equal(db.challenge({ key, device: "X" }).error, "invalid");
  assert.throws(() => db.issue(-1));
  assert.throws(() => db.renew(id, 1));
});

test("expiration starts at activation, retries preserve it, renewal and revocation work", (t) => {
  const db = fixture(t),
    c = machine();
  const { key, id } = db.issue(7);
  db.advance(20 * DAY);
  assert.deepEqual(
    activate(db, c, { key: key.toLowerCase().replaceAll("-", " ") }),
    { id, ttl: 900_000 },
  );
  db.advance(7 * DAY - 1);
  assert.equal(activate(db, c, { key }).ttl, 1);
  assert.equal(activate(db, c, { id }).ttl, 1);
  db.advance(1);
  assert.equal(activate(db, c, { id }).error, "expired");
  assert.equal(activate(db, c, { key }).error, "expired");
  db.renew(id, 30);
  db.renew(id, 1);
  db.advance(31 * DAY - 7);
  assert.equal(activate(db, c, { id }).ttl, 7);
  db.revoke(id);
  assert.equal(activate(db, c, { id }).error, "revoked");
  assert.equal(activate(db, c, { key }).error, "revoked");
  assert.throws(() => db.renew(id, 30));
});

test("challenges are single-use, expire after a minute and reject a different signer", (t) => {
  const db = fixture(t),
    c = machine(),
    other = machine();
  const { key, id } = db.issue(1);
  const challenge = () => db.challenge({ key, device: c.device });
  const wrong = challenge();
  assert.equal(db.finish(other.proof(wrong)).error, "invalid");
  assert.equal(db.finish(c.proof(wrong)).error, "invalid");
  const stale = challenge();
  db.advance(60_000);
  assert.equal(db.finish(c.proof(stale)).error, "invalid");
  const proof = c.proof(challenge());
  assert.equal(db.finish(proof).id, id);
  assert.equal(db.finish(proof).error, "invalid");
  assert.equal(activate(db, other, { key }).error, "bound");
  assert.equal(activate(db, other, { id }).error, "bound");
});

test("two independent SQLite clients racing for one license yield a single binding", async (t) => {
  const { dir, open } = temporaryStores(t, "pk-foto-test-");
  const file = join(dir, "license.sqlite");
  const db = fixture(t, file, open);
  const { key } = db.issue(30);
  const devices = [machine(), machine()];
  const barrier = new SharedArrayBuffer(4);
  const workers = devices.map((c) => {
    const proof = c.proof(db.challenge({ key, device: c.device }));
    const url = new URL("./store.mjs", import.meta.url).href;
    return new Worker(
      `
      const {parentPort,workerData:d}=require('node:worker_threads');
      import(d.url).then(({openStore})=>{
        const store=openStore(d.file,d.secret,()=>Date.UTC(2026,0,1));
        const word=new Int32Array(d.barrier);
        if(Atomics.add(word,0,1)===0)Atomics.wait(word,0,1,5000);
        else Atomics.notify(word,0);
        const result=store.finish(d.proof);
        store.close();
        parentPort.postMessage(result);
      });
    `,
      { eval: true, workerData: { file, secret, url, proof, barrier } },
    );
  });
  const results = await Promise.all(
    workers.map(async (w) => (await once(w, "message"))[0]),
  );
  assert.equal(results.filter((r) => r.error === "bound").length, 1);
  assert.equal(results.filter((r) => r.ttl === 900_000).length, 1);
});

test("HTTP endpoints validate a full activation and limit requests", async (t) => {
  const db = fixture(t),
    c = machine();
  const { key, id } = db.issue(1);
  const server = createLicenseServer(db);
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  t.after(() => server.close());
  const request = (route, data) =>
    fetch("http://127.0.0.1:" + server.address().port + "/v1/" + route, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(data),
    });
  const challenge = await (
    await request("challenge", { key, device: c.device })
  ).json();
  assert.deepEqual(await (await request("finish", c.proof(challenge))).json(), {
    id,
    ttl: 900_000,
  });
  assert.equal((await request("issue", { days: 7 })).status, 404);
  assert.equal((await request("challenge", {})).status, 403);
  for (let attempts = 0; attempts < 122; attempts++) {
    if ((await request("challenge", {})).status === 429) return;
  }
  assert.fail("Rate limit was never applied");
});

test("CLI issuance survives a restart and persists a digest only", async (t) => {
  const { spawnSync } = await import("node:child_process");
  const { readFileSync } = await import("node:fs");
  const { fileURLToPath } = await import("node:url");
  const { dir, open } = temporaryStores(t, "pk-foto-cli-");
  const file = join(dir, "licenses.sqlite");
  function cli(...args) {
    const script = fileURLToPath(new URL("./cli.mjs", import.meta.url));
    const response = spawnSync(process.execPath, [script, ...args], {
      encoding: "utf8",
      env: { ...process.env, PK_LICENSE_SECRET: secret, PK_LICENSE_DB: file },
    });
    assert.equal(response.status, 0, response.stderr);
    return response.stdout;
  }
  const { key, id } = JSON.parse(cli("issue", "7"));
  const c = machine();
  const db = open(file, secret);
  assert.equal(activate(db, c, { key }).id, id);
  assert.equal(readFileSync(file).includes(key), false);
  assert.equal(readFileSync(file).includes(key.replaceAll("-", "")), false);
  cli("renew", id, "30");
  cli("revoke", id);
  assert.equal(activate(db, c, { id }).error, "revoked");
});

test("copied app data on another device is rejected and reinstall never resets expiry", (t) => {
  const db = fixture(t);
  const original = machine();
  const copiedDevice = machine();
  const { key, id } = db.issue(7);

  // Initial activation on original machine.
  assert.deepEqual(activate(db, original, { key }), { id, ttl: 900_000 });

  // Advance 5 days, then simulate copying license.id to another machine.
  db.advance(5 * DAY);
  assert.equal(activate(db, copiedDevice, { id }).error, "bound");
  assert.equal(activate(db, copiedDevice, { key }).error, "bound");

  // Reinstall or upgrade retry on original machine keeps the exact remaining 2 days.
  assert.deepEqual(activate(db, original, { key }), { id, ttl: 900_000 });
  db.advance(2 * DAY - 500);
  assert.equal(activate(db, original, { key }).ttl, 500);
  assert.equal(activate(db, original, { id }).ttl, 500);
  db.advance(500);
  assert.equal(activate(db, original, { key }).error, "expired");
  assert.equal(activate(db, original, { id }).error, "expired");
});

test("healthz endpoint, CLI status and atomic online SQLite backup work cleanly", async (t) => {
  const { spawnSync } = await import("node:child_process");
  const { fileURLToPath } = await import("node:url");
  const { dir, open } = temporaryStores(t, "pk-foto-backup-");
  const file = join(dir, "licenses.sqlite");
  const backupFile = join(dir, "backup.sqlite");
  const script = fileURLToPath(new URL("./cli.mjs", import.meta.url));
  const cli = (...args) => {
    const res = spawnSync(process.execPath, [script, ...args], {
      encoding: "utf8",
      env: { ...process.env, PK_LICENSE_SECRET: secret, PK_LICENSE_DB: file },
    });
    assert.equal(res.status, 0, res.stderr);
    return res.stdout;
  };

  const { key, id } = JSON.parse(cli("issue", "30"));
  const c = machine();
  const db = open(file, secret);
  assert.equal(activate(db, c, { key }).id, id);

  const st = JSON.parse(cli("status", id));
  assert.equal(st.id, id);
  assert.equal(st.durationDays, 30);
  assert.equal(st.bound, true);
  assert.equal(st.revoked, false);
  assert.equal(st.active, true);
  assert.equal("digest" in st, false);

  // Atomic online backup via VACUUM INTO preserves active bindings and rejects overwrite.
  cli("backup", backupFile);
  const restored = open(backupFile, secret);
  assert.equal(activate(restored, c, { id }).id, id);
  const overwrite = spawnSync(process.execPath, [script, "backup", backupFile], {
    encoding: "utf8",
    env: { ...process.env, PK_LICENSE_SECRET: secret, PK_LICENSE_DB: file },
  });
  assert.notEqual(overwrite.status, 0);

  // GET /healthz responds 200 without requiring JSON Content-Type.
  const server = createLicenseServer(db);
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  t.after(() => server.close());
  const health = await fetch(
    "http://127.0.0.1:" + server.address().port + "/healthz",
  );
  assert.equal(health.status, 200);
  assert.deepEqual(await health.json(), { ok: true });
});
