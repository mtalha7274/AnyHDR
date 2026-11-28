# Build the portable beta zip: AnyHDR-vX.Y.Z-win64.zip
$ErrorActionPreference = "Stop"
$meta = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
$version = ($meta.packages | Where-Object { $_.name -eq "anyhdr" }).version
$name = "AnyHDR-v$version-win64"
$stage = "dist/$name"
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item target/release/anyhdr.exe "$stage/AnyHDR.exe"
Copy-Item README.md, BETA.md, THIRD_PARTY_NOTICES.md $stage
New-Item -ItemType Directory -Force -Path "$stage/docs" | Out-Null
Copy-Item docs/FEEDBACK_TEMPLATE.md, docs/TECHNICAL.md, docs/MACOS.md "$stage/docs"
New-Item -ItemType Directory -Force -Path "$stage/docs/images" | Out-Null
Copy-Item docs/images/*.png "$stage/docs/images"
Compress-Archive -Path "$stage/*" -DestinationPath "dist/$name.zip" -Force
# Standalone exe too: it needs nothing else (shaders are embedded, the D3D
# compiler ships with Windows 10/11).
Copy-Item target/release/anyhdr.exe "dist/AnyHDR-v$version-win64.exe"
Write-Host "Created dist/$name.zip and dist/AnyHDR-v$version-win64.exe"
