# Privacy

Smart Cleaner runs locally. It has no analytics endpoint, account, cloud backup or crash upload. The installer may download WebView2 if it is missing. Windows, WebView2, software installers and GitHub have separate privacy practices.

## Data on this PC

- The last completed index contains paths, sizes, timestamps, inferred categories, app associations and optional BLAKE3 hashes. Duplicate detection reads file contents locally.
- History records paths, timestamps, outcomes and byte counts. The view shows the most recent 250 entries. Older rows can remain in the database.
- While running, the app samples process paths every 30 seconds and compares them to registered applications. It stores per-app observation counts, session counts and timestamps. Process paths are used in memory.
- The app keeps SQLite databases under `%LOCALAPPDATA%\local.smartcleaner.desktop`. WebView2 local storage holds the language, theme and scan preferences.
- Smart Vault retains the actual files on their original volume and their metadata in the index database. It does not provide encryption. Automatic expiry is off by default.

## Your controls

Restore anything you need before removing application data. Deleting the vault index can prevent recovery. Close Smart Cleaner before removing the local profile. Removing a file from Smart Vault does not erase previous history entries or securely overwrite the disk.

Do not attach real databases, vault files, access tokens or screenshots showing personal paths to an issue. Use a separate test directory.
