# Contributing

Use Windows 11 x64, Node.js 22.12 or newer, stable Rust MSVC, the Visual Studio C++ build tools, Windows SDK and WebView2. Run these commands from the project directory in PowerShell.

```powershell
npm.cmd ci
npm.cmd run tauri -- dev
```

Before opening a pull request, explain the problem, expected behavior and steps to reproduce. Keep both JSON catalogs in sync. Include screenshots with disposable data for UI changes. Keep dependency lock files current.

```powershell
npm.cmd run build
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --release --locked --features custom-protocol --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --release --locked --features custom-protocol --manifest-path src-tauri/Cargo.toml
npm.cmd run tauri -- build --bundles nsis,msi
./scripts/package.ps1
```

Tests perform real moves and deletions inside newly created test directories. Use an isolated writable temporary directory named Temp or Tmp and set both TEMP and TMP to it for the test process. Never run deletion tests against personal files. Cover protected files, links, changed inputs, cancellation and recovery when modifying cleanup.

The Windows workflow produces installers and checksums as artifacts. Publishing a GitHub Release is a separate owner action. See [security reporting](SECURITY.md) for sensitive issues.
