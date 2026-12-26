# Smart Cleaner

**Windows 11 x64 · v0.2.0 · MIT**　[Русский](README.ru.md) · [Release notes](docs/release-v0.2.0.md)

Find out what takes up disk space before deciding what to remove. Smart Cleaner scans local folders and drives, explains its classification and keeps recoverable items on the original drive. It works locally without an account.

![Smart Cleaner dashboard with a completed test scan](docs/screenshots/dashboard.png)

## Install

Choose one package from **Releases → v0.2.0**. The EXE installs for the current user. The MSI supports Windows Installer deployments. Both require WebView2. The installer may download it if missing.

The installers are unsigned. Compare the output below with the matching line in `SHA256SUMS.txt`.

```powershell
Get-FileHash .\Smart-Cleaner-0.2.0-x64-setup.exe -Algorithm SHA256
```

## Start with one folder

1. In **Smart Scan**, choose a folder. Turn on duplicate detection if you want full BLAKE3 comparisons of eligible files with matching sizes. You can stop a scan without losing your previous completed index.
2. In **Disk Analyzer**, open a block to explore a directory. Open file details to see its purpose, evidence and possible consequences of removal.
3. In **Junk Cleaner**, review the paths and choose **Preview**. Low-risk items are identified by rules for location, age, format and metadata. Review yellow items carefully. Protected and unknown files are blocked.
4. Leave **Safe Delete** selected for recovery. Moving files into Smart Vault frees **0 bytes**. Permanent Delete bypasses both recovery bins.

![Disk Analyzer showing the real test directory](docs/screenshots/analyzer.png)

## Recover files

In **Smart Vault**, search by path or filter by drive and type. Restore selected items together. If a name is taken, the app adds a number. Reconnect removable drives with their original drive letters.

There is no fixed size limit. Expiry is off by default. Enabling 7, 14 or 30 days immediately removes expired items and schedules checks at startup and hourly while the app is open. **Restore needed files before removing the app or its data.**

![Smart Vault showing eight temporary files](docs/screenshots/vault.png)

<details>
<summary>Scan, cleanup preview, history and settings</summary>

![Smart Scan](docs/screenshots/scan.png)
![Cleanup preview](docs/screenshots/cleanup.png)
![History](docs/screenshots/history.png)
![Settings](docs/screenshots/settings.png)

</details>

Screenshots use an isolated profile and a scan of 47 disposable files. Drive capacity comes from Windows. The application inventory is omitted for privacy.

## Limits and development

Application activity is sampled every 30 seconds while Smart Cleaner runs. Short sessions may be missed. Folder sizes reflect accessible file lengths. Compression, hard links and other programs can affect free-space changes. Links and junctions are skipped.

The desktop app uses Rust, Tauri 2, React, TypeScript, SQLite and Rayon. See [build and test instructions](CONTRIBUTING.md), [privacy](PRIVACY.md), [security](SECURITY.md), [changes](CHANGELOG.md), [roadmap](ROADMAP.md) and the [MIT license](LICENSE).
