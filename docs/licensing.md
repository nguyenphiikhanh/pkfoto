# PK-Foto licensing on Windows

This implementation pairs a Windows CNG credential with a license in an independent Node.js service. The Windows application talks to that service over HTTPS. Keep the database, secret and administrative CLI on the server. R2 holds public release artifacts only.

## Run a local development service

Use Node.js 22.23 or later with `node:sqlite`. The service uses only Node built-ins. Run the following in PowerShell from the repository root for a disposable local trial.

```powershell
$env:PK_LICENSE_DB = Join-Path $env:TEMP "pk-foto-$([guid]::NewGuid()).sqlite"
$env:PK_LICENSE_SECRET = node -e "console.log(require('node:crypto').randomBytes(32).toString('hex'))"
node license-service/cli.mjs issue 7
node license-service/cli.mjs serve
```

Copy the key shown once by the issue command. Start `npm run dev` in another terminal and enter the key when prompted. The debug client defaults to `http://127.0.0.1:8787`. Stopping the server with Ctrl+C leaves the temporary database on disk. Reuse the same database and secret within the original terminal to preserve the trial. Each run of the setup block creates a separate trial database.

## Administrative operations

Run the CLI with the same database and secret as the server. The commands below use a placeholder license ID from the issue response. Store that ID with the customer record. Keep the activation key out of logs.

```text
node license-service/cli.mjs issue 30
node license-service/cli.mjs status LICENSE_ID
node license-service/cli.mjs renew LICENSE_ID 30
node license-service/cli.mjs revoke LICENSE_ID
node license-service/cli.mjs backup /var/backups/pk-foto/licenses-2026-12-22.sqlite
```

- Issuance generates a 128-bit random key and stores a keyed digest. Preserve the server secret if the database is restored.
- Activation starts the term at the first successful proof of possession. One day is 24 hours. Repeated requests preserve the original expiration. Renewal extends an active term or starts a new term for the same credential after expiry.
- Revocation blocks future checks. Existing sessions expire within 15 minutes. Changing the Windows user profile, losing the key store or replacing hardware can require a replacement license. There is no automatic transfer. To replace a credential, revoke the previous license and allow outstanding leases to expire before activating a replacement.
- The Windows platform provider is tried first for new keys, then Windows software key storage. A previously registered software key is reused. Access is tied to a user-scoped P-256 credential. The service does not attest hardware. A copied software credential or a compromised client falls outside this protection. The macOS credential adapter is pending and fails closed.

## Run tests

```text
node license-service/service.test.mjs
cargo test --manifest-path src-tauri/Cargo.toml license::
```

The Node suite runs locally, uses two SQLite connections to race activation and binds a temporary HTTP server to loopback. Run the Rust credential test on Windows. For native acceptance, activate on a Windows machine, restart, renew, try the same key on a second machine, disconnect the network and revoke while the user is editing. Check that license loss preserves work and blocks new protected operations. Test both the platform and software providers, sleep and resume, clock changes and an in-place application upgrade.

## Service deployment

1. Set `PK_LICENSE_DB` to an absolute path in a private, backed-up directory outside the repository. Store a stable, randomly generated 64-digit hex `PK_LICENSE_SECRET` in a secret manager. Run the service under a restricted account. Limit administrative access to the CLI.
2. Run one `node license-service/cli.mjs serve` instance behind a TLS reverse proxy on the same host. Set `X-Real-IP` to the verified client IP at the proxy, overwriting user input. Disable request-body logging and caching, enforce body limits and apply rate limits at the edge. The service also accepts at most 60 API requests per minute per address in the current process. Each successful check takes two requests.
3. Set `PK_LICENSE_URL` to the HTTPS origin at desktop build time. No private administration secret belongs in a desktop build. Do not release until the native Windows client has successfully activated against the production configuration.
4. Use a single authoritative database. Independent database replicas accepting writes could each bind the same license. This prototype uses SQLite transactions on one server. It has no Cloudflare Workers deployment or D1 migration. Reference production templates (`pk-foto-license.service`, `Caddyfile.example` and `backup-cron.sh`) live in `license-service/deploy/`.

## Protocol

The client sends a device public key with an activation key or saved license ID to `POST /v1/challenge`. A single-use nonce expires after 60 seconds. The client signs a domain-separated message with Windows CNG and posts the signature and nonce to `POST /v1/finish`. A serialized SQLite write transaction checks the license status and binds the device before returning an opaque ID and a session duration in milliseconds. Only the opaque ID is written into the application's local data folder.

The Windows key blob supplies two big-endian coordinates as described by [Microsoft's ECC key blob documentation](https://learn.microsoft.com/en-us/windows/win32/api/bcrypt/ns-bcrypt-bcrypt_ecckey_blob). The service verifies the raw signature via the [Node.js IEEE P1363 verification option](https://nodejs.org/api/crypto.html#cryptoverifyalgorithm-data-key-signature-callback).
