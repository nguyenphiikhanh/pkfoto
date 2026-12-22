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
    case "serve":
      createLicenseServer(store).listen(8787, "127.0.0.1", () => {
        console.log("License API listening on 127.0.0.1:8787");
      });
      break;
    case "issue":
      console.log(JSON.stringify(store.issue(Number(arg))));
      break;
    case "renew":
      store.renew(arg, Number(extra));
      break;
    case "revoke":
      store.revoke(arg);
      break;
    default:
      throw Error(
        "Usage: node cli.mjs serve | issue DAYS | renew ID DAYS | revoke ID",
      );
  }
} finally {
  if (command !== "serve") store.close();
}
