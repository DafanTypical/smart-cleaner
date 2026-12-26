# Security policy

Security fixes target the latest public release. No support period is guaranteed.

Use the repository's **Security → Report a vulnerability** option if available. Otherwise, open an issue requesting a private contact channel without including the vulnerability, personal paths or private data. Include the version, Windows build, impact and a reproduction using disposable files in your private report.

## Safety boundaries

- Run as a standard user. Review each selection and close apps that may still be writing to the files.
- Classification is heuristic. A low-risk label cannot prove that a file is disposable.
- Links and reparse points are excluded. The app rechecks eligibility and metadata before cleanup. Do not use it on folders controlled by an untrusted party or changing concurrently.
- Smart Vault is local recovery storage. Keep independent backups. Permanent deletion bypasses both recovery bins.
- The v0.2.0 packages are unsigned. Compare SHA-256 values with the published checksums to detect file changes. A matching checksum alone does not authenticate a publisher.
