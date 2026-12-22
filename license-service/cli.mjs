import { openStore } from "./store.mjs";
import { createLicenseServer } from "./http.mjs";

process.umask(0o077);
const store = openStore(
  process.env.PK_LICENSE_DB,
  process.env.PK_LICENSE_SECRET,
);
const [command, arg, extra] = process.argv.slice(2);
try {
  switch (command) {
    case "serve": {
      const host = process.env.PK_LICENSE_BIND || "127.0.0.1";
      const port = Number(process.env.PK_LICENSE_PORT || 8787);
      if (!Number.isInteger(port) || port < 1 || port > 65535)
        throw Error("Invalid PK_LICENSE_PORT");
      const server = createLicenseServer(store);
      server.listen(port, host, () => {
        console.log(`License API listening on ${host}:${port}`);
      });
      const shutdown = () => {
        server.close(() => {
          store.close();
          process.exit(0);
        });
      };
      process.on("SIGINT", shutdown);
      process.on("SIGTERM", shutdown);
      break;
    }
    case "issue":
      console.log(JSON.stringify(store.issue(Number(arg))));
      break;
    case "renew":
      store.renew(arg, Number(extra));
      break;
    case "revoke":
      store.revoke(arg);
      break;
    case "status":
      console.log(JSON.stringify(store.status(arg)));
      break;
    case "backup":
      store.backup(arg);
      break;
    default:
      throw Error(
        "Usage: node cli.mjs serve | issue DAYS | renew ID DAYS | revoke ID | status ID | backup FILE",
      );
  }
} finally {
  if (command !== "serve") store.close();
}
