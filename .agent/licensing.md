# PK-Foto licensing specification

## Required behavior

- Require a valid activation key before first use. Keep activation, language selection and required updates accessible while locked.
- Bind each key to one machine. Reject a different machine even if it submits the correct key.
- Enforce expiration. An expired key cannot authorize new work. Do not delete user files or edits when access is locked.

## Windows implementation status

The current Windows implementation uses a user-scoped CNG credential, with a preference for a platform provider and a software fallback. The [licensing guide](../docs/licensing.md) covers the standalone Node.js and SQLite service. One license binds to one verified credential. Strict physical-device attestation and deployment remain pending. The Mac adapter is deferred.

## Design defaults pending product confirmation

### Issuance and expiration

1. Generate 16 random bytes per key with an operating system cryptographically secure random number generator. Encode as 26 Crockford Base32 characters, prefix with PKF and group for readability. Show the key only at issuance.
2. Normalize case and separators, validate the format and store a unique HMAC-SHA-256 digest using a server-only secret. Never log plaintext keys. Keep secrets out of Git, R2 and client builds.
3. Store the duration, first activation time, expiry, binding and revocation state on a private licensing server. Suggested durations are 7, 30, 90 and 365 days. Use UTC server time. Set expiry once on first successful activation to activation time plus duration in 24-hour days. Reject at or after expiry. A retry, reinstall or update must never reset the term.

### Activation and enforcement

- Use HTTPS and rate limit activation attempts. Generate a persistent device key pair using the platform keystore. Prefer a hardware-backed non-exportable private key. Prove possession by signing a fresh, single-use server challenge tied to the request. Bind the verified public key to the license. Do not rely on a MAC address or a client-supplied machine ID alone.
- Lock the license row in a database transaction before checking status and binding. Reject revoked or expired keys. If unbound, write the binding and dates together. If already bound, accept only the same verified key pair. Commit before granting access.
- After activation, retain an opaque license ID and the device key reference. Revalidate online at startup and every 15 minutes. Authorize protected Rust commands and editor access only while a verified session is valid. Cap the session at the earlier of the next check and license expiry. Use server time and a monotonic countdown. Recheck on resume. If validation fails, preserve work and provide retry and renewal options in English and Vietnamese.
- Never silently bind a new device after reinstall or hardware changes. If the original credential is lost, require support review. Any approved transfer must invalidate the previous binding and wait for existing sessions to expire before granting access. Preserve the original expiry.
- A software-only credential may be copied. Decide whether to require hardware-backed proof on supported devices or accept that limitation. Online validation, transfer policy and term start are recommendations.

## Acceptance tests

Check missing, invalid, revoked and expired keys, exact expiry during use, concurrent activation on two machines, retries on the same machine, clock changes, sleep and resume, network outages, copied app data, updates and reinstalls on Windows and macOS. Verify that only one concurrent device wins and that retries never extend expiry.
