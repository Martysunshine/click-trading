<#
.SYNOPSIS
  Builds the Windows installers of Click Trading and Click Widget.

.DESCRIPTION
  Runs `pnpm install --frozen-lockfile` and `tauri build` for both apps (per-user NSIS installers,
  see apps/*/src-tauri/tauri.windows.conf.json) and copies the installers to
  release\<version>\windows\ under their release names (scripts/release.mjs).

  Usually started with `pnpm release:windows`. Works in Windows PowerShell 5.1 and PowerShell 7.
  See docs/release.md.
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Write-Step([string]$Message) {
  Write-Host ''
  Write-Host "==> $Message" -ForegroundColor Cyan
}

# Runs a native command and stops on a non-zero exit code, which $ErrorActionPreference ignores.
function Invoke-Checked([string]$Command, [string[]]$Arguments) {
  & $Command @Arguments
  if ($LASTEXITCODE -ne 0) {
    throw "'$Command $($Arguments -join ' ')' failed with exit code $LASTEXITCODE."
  }
}

if ($env:OS -ne 'Windows_NT') { throw 'build-windows.ps1 runs on Windows only.' }
foreach ($tool in 'node', 'pnpm', 'cargo') {
  if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
    throw "$tool was not found on PATH. Install the prerequisites listed in docs/release.md."
  }
}

$repo = Split-Path -Parent $PSScriptRoot
Push-Location $repo
try {
  # cargo cannot replace an executable that is running, and a development copy of Click Widget
  # often runs from target\release.
  $targetDir = Join-Path $repo 'target'
  $running = @(Get-Process -Name 'click-widget', 'click-trading' -ErrorAction SilentlyContinue |
      Where-Object { $_.Path -and $_.Path.StartsWith($targetDir, [StringComparison]::OrdinalIgnoreCase) })
  if ($running.Count -gt 0) {
    $paths = ($running | ForEach-Object { $_.Path }) -join ', '
    throw "Quit these first (tray icon > Quit, or close the window): $paths"
  }

  $version = & node scripts/release.mjs version
  if ($LASTEXITCODE -ne 0) { throw 'Could not read the release version (see the message above).' }

  Write-Step "Click Trading and Click Widget $version for Windows"
  Invoke-Checked 'pnpm' @('install', '--frozen-lockfile')

  # Collected right after each build, like on macOS and Linux, where a second build removes the
  # first app's disk image or AppImage.
  foreach ($app in 'widget', 'trading') {
    Write-Step "tauri build (@click/$app)"
    Invoke-Checked 'pnpm' @('--filter', "@click/$app", 'tauri', 'build')
    Invoke-Checked 'node' @('scripts/release.mjs', 'collect', 'windows', '--app', $app)
  }

  Write-Step "Done: release\$version\windows"
  Get-ChildItem -Path (Join-Path $repo "release\$version\windows") -File |
    Format-Table -AutoSize Name, @{ Label = 'Size (MB)'; Expression = { '{0:N1}' -f ($_.Length / 1MB) } }
}
finally {
  Pop-Location
}
