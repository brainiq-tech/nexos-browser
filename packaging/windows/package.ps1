# Builds NexOS Browser for Windows and stages it in target\package\windows:
#   nexos-browser.exe  CEF's bootstrap (it starts the browser inside
#                      Chromium's sandbox)
#   nexos-browser.dll  the browser itself, loaded by the bootstrap
#   CEF's runtime files, the lists, the licence.
# Then builds the installer with Inno Setup (installer.iss).
$ErrorActionPreference = "Stop"
# A program that fails (cargo, ISCC…) stops the script too (PowerShell 7.4).
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Join-Path $PSScriptRoot "..\..")
if (-not $env:CEF_PATH) { $env:CEF_PATH = Join-Path $env:LOCALAPPDATA "nexos\cef" }

cargo build --release --locked -p nexos-browser
# The same code as a DLL, for the bootstrap.
cargo rustc --release --locked -p nexos-browser --lib --crate-type cdylib

$rel = "target\release"
$out = "target\package\windows"
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force $out | Out-Null

# CEF's runtime, from its own folder (where the build copies it depends on
# the version of Rust).
$lib = Get-ChildItem -Recurse -Filter "libcef.dll" $env:CEF_PATH | Select-Object -First 1
if (-not $lib) { throw "libcef.dll isn't in the CEF distribution at $env:CEF_PATH" }
$cef = $lib.DirectoryName
$runtime = @("libcef.dll", "chrome_elf.dll", "d3dcompiler_47.dll", "dxcompiler.dll", "dxil.dll",
             "libEGL.dll", "libGLESv2.dll", "vk_swiftshader.dll", "vk_swiftshader_icd.json",
             "vulkan-1.dll", "v8_context_snapshot.bin", "icudtl.dat", "resources.pak",
             "chrome_100_percent.pak", "chrome_200_percent.pak")
foreach ($f in $runtime) {
  if (Test-Path "$cef\$f") { Copy-Item "$cef\$f" $out } else { Write-Host "not in this CEF: $f" }
}
Copy-Item -Recurse "$cef\locales" "$out\locales"

# The bootstrap from the CEF distribution, named after the program; it
# loads the DLL with the same name.
$boot = Get-ChildItem -Recurse -Filter "bootstrap.exe" $env:CEF_PATH | Select-Object -First 1
if (-not $boot) { throw "bootstrap.exe isn't in the CEF distribution at $env:CEF_PATH" }
Copy-Item $boot.FullName "$out\nexos-browser.exe"
Copy-Item "$rel\nexos_browser.dll" "$out\nexos-browser.dll"

bash packaging/fetch-lists.sh ("$out/filters" -replace "\\", "/")
Copy-Item LICENSE "$out\LICENSE.txt"
python packaging/licences.py "$out/licences"

# The icon, from the PNG.
python -c "from PIL import Image; Image.open('packaging/linux/nexos-browser.png').save('target/package/nexos-browser.ico', sizes=[(16,16),(32,32),(48,48),(64,64),(128,128),(256,256)])"

$version = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages |
  Where-Object { $_.name -eq "nexos-browser" } | Select-Object -ExpandProperty version
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" "/DVersion=$version" "/DSource=$((Resolve-Path $out).Path)" `
  "/DIcon=$((Resolve-Path 'target\package\nexos-browser.ico').Path)" "/O$((Resolve-Path 'target\package').Path)" `
  "packaging\windows\installer.iss"
Write-Host "Installer: target\package\NexOS-Browser-Setup-$version.exe"
