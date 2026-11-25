# Builds Chromium (CEF) with H.264 and AAC turned on for Windows x64, at the
# version NexOS Browser uses, and installs it for cargo (see build-cef.sh for
# the Linux/macOS twin and README.md for the licence notes).
#
#   powershell -ExecutionPolicy Bypass -File packaging\cef-build\build-cef.ps1
#   $env:CEF_PATH = "$env:LOCALAPPDATA\nexos\cef-codecs"
#   powershell -File packaging\windows\package.ps1
#
# Needs: Visual Studio 2022 with "Desktop development with C++", the
# Windows 11 SDK (10.0.26100) with its Debugging Tools, Git and Python 3;
# about 32 GB of memory and 200 GB free on the build drive.
# NOT YET TESTED: written from CEF's Windows build instructions.
$ErrorActionPreference = "Stop"

$CefBranch = "8078"
$CefCommit = "cf671c0"   # its Chromium: 156.0.8078.80
$Work = if ($env:CEF_WORK) { $env:CEF_WORK } else { "C:\cef-build" }
$Out = if ($env:CEF_OUT) { $env:CEF_OUT } else { "$env:LOCALAPPDATA\nexos\cef-codecs" }
New-Item -ItemType Directory -Force $Work | Out-Null

$drive = (Get-Item $Work).PSDrive
if ($drive.Free / 1GB -lt 150) {
  throw "Only $([int]($drive.Free / 1GB)) GB free on $($drive.Name):; Chromium needs about 200 GB."
}

if (-not (Test-Path "$Work\depot_tools")) {
  git clone --depth 1 https://chromium.googlesource.com/chromium/tools/depot_tools.git "$Work\depot_tools"
}
Invoke-WebRequest -UseBasicParsing -OutFile "$Work\automate-git.py" `
  "https://raw.githubusercontent.com/chromiumembedded/cef/$CefBranch/tools/automate/automate-git.py"

$env:DEPOT_TOOLS_WIN_TOOLCHAIN = "0"   # use the installed Visual Studio
$env:GN_DEFINES = "is_official_build=true proprietary_codecs=true ffmpeg_branding=Chrome chrome_pgo_phase=0 symbol_level=0 enable_widevine=true"
$env:CEF_ARCHIVE_FORMAT = "tar.bz2"
$env:PATH = "$Work\depot_tools;$env:PATH"

python "$Work\automate-git.py" `
  --download-dir="$Work\code" `
  --depot-tools-dir="$Work\depot_tools" `
  --branch=$CefBranch --checkout=$CefCommit `
  --minimal-distrib-only --no-debug-build --build-target=cefsimple `
  --no-distrib-docs --force-config --force-build --no-chromium-history --no-distrib-symbols --x64-build
if ($LASTEXITCODE -ne 0) { throw "the Chromium build failed" }

$archive = Get-ChildItem "$Work\code\chromium\src\cef\binary_distrib\cef_binary_*_minimal.tar.bz2" |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
Write-Host "Built $($archive.FullName)"

# Lay it out the way cef-rs expects: Release + Resources at the top.
$tmp = "$Out.new"
Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $tmp | Out-Null
tar -xjf $archive.FullName -C $tmp
$src = Join-Path $tmp ($archive.Name -replace '\.tar\.bz2$', '')
$dest = Join-Path $tmp "cef"
Move-Item "$src\Release" $dest
Get-ChildItem "$src\Resources" | Move-Item -Destination $dest
foreach ($f in "CMakeLists.txt", "cmake", "include", "libcef_dll", "CREDITS.html") {
  Move-Item "$src\$f" $dest
}
$sha1 = (Get-FileHash -Algorithm SHA1 $archive.FullName).Hash.ToLower()
"{`n  `"type`": `"minimal`",`n  `"name`": `"$($archive.Name)`",`n  `"sha1`": `"$sha1`"`n}" |
  Set-Content -NoNewline -Encoding ascii "$dest\archive.json"
Remove-Item -Recurse -Force $Out -ErrorAction SilentlyContinue
Move-Item $dest $Out
Remove-Item -Recurse -Force $tmp
Write-Host "Installed in $Out. Now set CEF_PATH=$Out and build NexOS Browser as usual."
