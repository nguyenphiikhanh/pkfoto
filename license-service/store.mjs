import {
  createHmac,
  createPublicKey,
  randomBytes,
  randomUUID,
  verify,
} from "node:crypto";
import { existsSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";

const DAY = 86_400_000;
const alphabet = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

function generate() {
  let n = BigInt("0x" + randomBytes(16).toString("hex"));
  let digits = "";
  for (let i = 0; i < 26; i++) {
    digits = alphabet[Number(n & 31n)] + digits;
    n >>= 5n;
  }
  return (
    "PKF-" +
    digits.slice(0, 20).match(/.{5}/g).join("-") +
    "-" +
    digits.slice(20)
  );
}

function term(days) {
  if (!Number.isSafeInteger(days) || days < 1 || days > 3650)
    throw Error("Expected 1 to 3650 days");
  return days * DAY;
}

function publicKey(device) {
  if (typeof device !== "string" || !/^[A-Za-z0-9_-]{86}$/.test(device))
    return null;
  const raw = Buffer.from(device, "base64url");
  if (raw.toString("base64url") !== device) return null;
  try {
    return createPublicKey({
      format: "jwk",
      key: {
        kty: "EC",
        crv: "P-256",
        x: raw.subarray(0, 32).toString("base64url"),
        y: raw.subarray(32).toString("base64url"),
      },
    });
  } catch {
    return null;
  }
}

export function openStore(file, secret, now = Date.now) {
  if (!secret || !/^[a-fA-F0-9]{64}$/.test(secret))
    throw Error("Set PK_LICENSE_SECRET to 32 random bytes encoded as hex");
  if (!file) throw Error("Set PK_LICENSE_DB to a private database path");
  const db = new DatabaseSync(file);
  if (file !== ":memory:") {
    db.exec("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;");
  }
  db.exec(`
    PRAGMA busy_timeout=5000;
    CREATE TABLE IF NOT EXISTS licenses (
      id TEXT PRIMARY KEY,
      digest TEXT NOT NULL UNIQUE,
      duration INTEGER NOT NULL,
      activated INTEGER,
      expires INTEGER,
      device TEXT,
      revoked INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE IF NOT EXISTS challenges (
      nonce TEXT PRIMARY KEY,
      target TEXT NOT NULL,
      device TEXT NOT NULL,
      activation INTEGER NOT NULL,
      deadline INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS deadlines ON challenges(deadline);
  `);
  function digest(key) {
    return createHmac("sha256", Buffer.from(secret, "hex"))
      .update(key.replace(/[- ]/g, "").toUpperCase())
      .digest("hex");
  }

  function transaction(fn) {
    db.exec("BEGIN IMMEDIATE");
    try {
      const result = fn();
      db.exec("COMMIT");
      return result;
    } catch (err) {
      db.exec("ROLLBACK");
      throw err;
    }
  }

  function issue(days) {
    const key = generate(),
      id = randomUUID();
    db.prepare("INSERT INTO licenses(id,digest,duration) VALUES(?,?,?)").run(
      id,
      digest(key),
      term(days),
    );
    return { id, key };
  }

  function renew(id, days) {
    const result = db
      .prepare(
        `UPDATE licenses SET expires=max(expires, ?)+?
      WHERE id=? AND revoked=0 AND activated IS NOT NULL`,
      )
      .run(now(), term(days), id);
    if (!result.changes)
      throw Error("Expected an activated, unrevoked license");
  }

  function revoke(id) {
    if (!db.prepare("UPDATE licenses SET revoked=1 WHERE id=?").run(id).changes)
      throw Error("Unknown license");
  }

  function status(id) {
    const row = db
      .prepare(
        "SELECT id, duration, activated, expires, device, revoked FROM licenses WHERE id=?",
      )
      .get(id);
    if (!row) throw Error("Unknown license");
    const time = now();
    const revoked = Boolean(row.revoked);
    const bound = Boolean(row.device);
    const active = !revoked && bound && row.expires > time;
    return {
      id: row.id,
      durationDays: Math.round(row.duration / DAY),
      activated: row.activated,
      expires: row.expires,
      bound,
      revoked,
      active,
    };
  }

  function backup(destPath) {
    if (!destPath || typeof destPath !== "string" || destPath.includes("\0"))
      throw Error("Invalid backup path");
    if (existsSync(destPath))
      throw Error("Backup destination already exists");
    db.prepare("VACUUM INTO ?").run(destPath);
  }

  function healthy() {
    return db.prepare("SELECT 1 AS ok").get()?.ok === 1;
  }

  function challenge({ key, id, device }) {
    if (!publicKey(device)) return { error: "invalid" };
    const activation = key != null;
    if (activation) {
      if (
        typeof key !== "string" ||
        !/^PKF[0-7][0-9A-HJKMNP-TV-Z]{25}$/i.test(key.replace(/[- ]/g, ""))
      )
        return { error: "invalid" };
    } else if (typeof id !== "string" || !/^[0-9a-f-]{36}$/.test(id)) {
      return { error: "invalid" };
    }
    const nonce = randomBytes(32).toString("base64url");
    const time = now();
    db.prepare("DELETE FROM challenges WHERE deadline<=?").run(time);
    db.prepare("INSERT INTO challenges VALUES(?,?,?,?,?)").run(
      nonce,
      activation ? digest(key) : id,
      device,
      Number(activation),
      time + 60_000,
    );
    return { nonce };
  }

  function finish({ nonce, signature }) {
    if (typeof nonce !== "string" || typeof signature !== "string")
      return { error: "invalid" };
    // A challenge is consumed even if signature verification fails.
    const proof = db
      .prepare("DELETE FROM challenges WHERE nonce=? RETURNING *")
      .get(nonce);
    if (!proof || proof.deadline <= now()) return { error: "invalid" };
    const message = Buffer.from("PK-Foto license v1\n" + nonce);
    if (
      !verify(
        "sha256",
        message,
        { key: publicKey(proof.device), dsaEncoding: "ieee-p1363" },
        Buffer.from(signature, "base64url"),
      )
    )
      return { error: "invalid" };

    return transaction(() => {
      const time = now();
      if (proof.deadline <= time) return { error: "invalid" };
      const lookup = proof.activation ? "digest" : "id";
      const row = db
        .prepare("SELECT * FROM licenses WHERE " + lookup + "=?")
        .get(proof.target);
      if (!row || (!proof.activation && !row.device))
        return { error: "invalid" };
      if (row.revoked) return { error: "revoked" };
      if (row.device && row.device !== proof.device) return { error: "bound" };
      if (!row.device) {
        row.expires = time + row.duration;
        db.prepare(
          "UPDATE licenses SET device=?, activated=?, expires=? WHERE id=?",
        ).run(proof.device, time, row.expires, row.id);
      }
      if (row.expires <= time) return { error: "expired" };
      return { id: row.id, ttl: Math.min(900_000, row.expires - time) };
    });
  }

  return {
    issue,
    renew,
    revoke,
    status,
    backup,
    healthy,
    challenge,
    finish,
    close: () => db.close(),
  };
}
