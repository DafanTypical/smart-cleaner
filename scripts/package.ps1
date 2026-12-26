$ErrorActionPreference = "Stop"
$version = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
$base = "src-tauri/target/release/bundle"
$stem = "Smart-Cleaner-$version-x64"
New-Item -ItemType Directory -Force release | Out-Null
Copy-Item -LiteralPath "$base/nsis/Smart Cleaner_${version}_x64-setup.exe" -Destination "release/$stem-setup.exe"
Copy-Item -LiteralPath "$base/msi/Smart Cleaner_${version}_x64_en-US.msi" -Destination "release/$stem.msi"
Get-FileHash -Algorithm SHA256 -LiteralPath "release/$stem-setup.exe","release/$stem.msi" |
  ForEach-Object { "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))" } |
  Set-Content -Encoding ascii release/SHA256SUMS.txt
