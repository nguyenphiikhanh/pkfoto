import { createServer } from "node:http";

export function createLicenseServer(store) {
  const attempts = new Map();
  let minute;
  return createServer(
    { requestTimeout: 10_000, headersTimeout: 5_000 },
    async (req, res) => {
      function send(status, body) {
        res.writeHead(status, {
          "content-type": "application/json",
          "cache-control": "no-store",
        });
        res.end(JSON.stringify(body));
      }
      if (req.method === "GET" && req.url === "/healthz") {
        try {
          return send(store.healthy() ? 200 : 503, { ok: store.healthy() });
        } catch {
          return send(503, { ok: false });
        }
      }
      if (
        req.method !== "POST" ||
        !["/v1/challenge", "/v1/finish"].includes(req.url)
      )
        return send(404, { error: "invalid" });
      if (req.headers["content-type"]?.split(";")[0] !== "application/json")
        return send(415, { error: "invalid" });
      const window = Math.floor(Date.now() / 60_000);
      if (window !== minute) {
        attempts.clear();
        minute = window;
      }
      // The service listens only on loopback. The TLS proxy must overwrite this header.
      const peer = req.headers["x-real-ip"] || req.socket.remoteAddress;
      const count = (attempts.get(peer) || 0) + 1;
      attempts.set(peer, count);
      if (count > 60) return send(429, { error: "unavailable" });
      let body;
      try {
        const chunks = [];
        let size = 0;
        for await (const chunk of req) {
          size += chunk.length;
          if (size > 2048) return send(413, { error: "invalid" });
          chunks.push(chunk);
        }
        body = JSON.parse(Buffer.concat(chunks).toString());
        if (!body || typeof body !== "object")
          return send(400, { error: "invalid" });
      } catch {
        return send(400, { error: "invalid" });
      }
      try {
        const reply =
          req.url === "/v1/challenge"
            ? store.challenge(body)
            : store.finish(body);
        send(reply.error ? 403 : 200, reply);
      } catch {
        send(503, { error: "unavailable" });
      }
    },
  );
}
