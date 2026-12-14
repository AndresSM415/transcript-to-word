# Runs on the Windows build host (copied over by scripts/release.ts):
#   powershell -NoProfile -ExecutionPolicy Bypass -File build-windows.ps1 -Tag v0.1.1 -Version 0.1.1
# Leaves the unsigned installer at %TEMP%\TranscripcionAWord_<version>_x64-setup.exe (ASCII name).
param([Parameter(Mandatory)] [string] $Tag, [Parameter(Mandatory)] [string] $Version)
$ErrorActionPreference = 'Stop'
Set-Location "$env:USERPROFILE\source\repos\transcript-to-word"

git fetch -q --tags --force origin  # a re-created tag must move here too
git checkout -q $Tag
if ($LASTEXITCODE -ne 0) { throw "checkout $Tag failed" }

cmd /c "bun install --frozen-lockfile > build.log 2>&1"
if ($LASTEXITCODE -ne 0) { Get-Content build.log -Tail 30; throw 'bun install failed' }
cmd /c "bun run fetch-llama >> build.log 2>&1"
if ($LASTEXITCODE -ne 0) { Get-Content build.log -Tail 30; throw 'fetch-llama failed' }
cmd /c "bun run tauri build >> build.log 2>&1"
if ($LASTEXITCODE -ne 0) { Get-Content build.log -Tail 30; throw 'tauri build failed' }

$setup = Get-ChildItem "src-tauri\target\release\bundle\nsis\*_${Version}_x64-setup.exe"
if (-not $setup) { throw "no installer for $Version" }
$out = Join-Path $env:TEMP "TranscripcionAWord_${Version}_x64-setup.exe"
Copy-Item $setup.FullName $out -Force
"built $out ($([math]::Round($setup.Length / 1MB, 1)) MB)"
