<#
.SYNOPSIS
  Builds the Linux packages of Click Trading and Click Widget (.deb, .rpm and .AppImage, x86_64)
  in Docker, from Windows.

.DESCRIPTION
  Same result as scripts/build-linux.sh: builds the image from scripts/linux/Dockerfile
  (Ubuntu 22.04, so the binaries run on glibc 2.35 and newer), copies the working tree into a
  fresh container without target, node_modules, dist, release and .git, builds both apps there and
  copies the packages to release\<version>\linux\ under their release names. Cargo, pnpm and Tauri
  caches live in named Docker volumes, so later builds are incremental.

  A Rust release build needs roughly 1 to 1.5 GB of memory per parallel compiler job and Docker
  Desktop's VM is often much smaller than the machine (.wslconfig), so the job count follows
  Docker's memory (2 for a VM of about 2 GB) unless $env:CARGO_BUILD_JOBS is set.

  Usually started with `pnpm release:linux`. Needs Docker Desktop and Node.js. Works in Windows
  PowerShell 5.1 and PowerShell 7. See docs/release.md.

.PARAMETER Image
  Tag of the build image. Default: $env:CT_DOCKER_IMAGE, else click-trading-linux:22.04.

.PARAMETER VolumePrefix
  Prefix of the cache volumes. Default: $env:CT_DOCKER_VOLUME_PREFIX, else click-trading.
#>
[CmdletBinding()]
param(
  [string]$Image = $(if ($env:CT_DOCKER_IMAGE) { $env:CT_DOCKER_IMAGE } else { 'click-trading-linux:22.04' }),
  [string]$VolumePrefix = $(if ($env:CT_DOCKER_VOLUME_PREFIX) { $env:CT_DOCKER_VOLUME_PREFIX } else { 'click-trading' })
)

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

# Runs a native command with all output discarded and returns whether it succeeded. The error
# preference is relaxed meanwhile: Windows PowerShell turns redirected stderr into errors.
function Test-Command([string]$Command, [string[]]$Arguments) {
  $previous = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try {
    & $Command @Arguments *> $null
    return ($LASTEXITCODE -eq 0)
  }
  finally {
    $ErrorActionPreference = $previous
  }
}

if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
  throw 'Docker was not found. Install Docker Desktop: https://docs.docker.com/desktop/'
}
if (-not (Test-Command 'docker' @('info'))) {
  throw 'Docker is not running. Start Docker Desktop and try again.'
}
if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
  throw 'Node.js was not found; it reads the release version. Install the prerequisites listed in docs/release.md.'
}
# The tar.exe that ships with Windows (bsdtar); a GNU tar earlier on PATH cannot read C:\ paths.
$tar = Join-Path $env:SystemRoot 'System32\tar.exe'
if (-not (Test-Path $tar)) { throw "$tar not found (it ships with Windows 10 1803 and later)." }

$repo = Split-Path -Parent $PSScriptRoot
$container = "ct-linux-build-$PID"
$work = Join-Path ([IO.Path]::GetTempPath()) "ct-linux-$PID"

Push-Location $repo
try {
  $version = & node scripts/release.mjs version
  if ($LASTEXITCODE -ne 0) { throw 'Could not read the release version (see the message above).' }
  $out = Join-Path $repo "release\$version\linux"

  # With cargo's default of one job per CPU, rustc gets killed for lack of memory in a small Docker
  # VM: 2 jobs for a VM of about 2 GB, one more per 1.5 GB above that.
  $memory = [long](& docker info --format '{{.MemTotal}}')
  $cpus = [int](& docker info --format '{{.NCPU}}')
  if ($env:CARGO_BUILD_JOBS) {
    $jobs = [int]$env:CARGO_BUILD_JOBS
  }
  elseif ($memory -lt 1.5GB) {
    $jobs = 1
  }
  else {
    $jobs = [int][math]::Min($cpus, [math]::Max(2, [math]::Floor($memory / 1.5GB)))
  }

  Write-Step "Click Trading and Click Widget $version for Linux (image $Image)"
  Write-Host ('Docker: {0:N0} MB memory, {1} CPUs; building with {2} parallel job(s) (CARGO_BUILD_JOBS overrides).' -f ($memory / 1MB), $cpus, $jobs)
  Invoke-Checked 'docker' @('build', '--platform', 'linux/amd64', '-t', $Image, '-f', 'scripts/linux/Dockerfile', 'scripts/linux')

  Write-Step 'Copying the source into the build container'
  New-Item -ItemType Directory -Force -Path $work | Out-Null
  $source = Join-Path $work 'source.tar'
  Invoke-Checked $tar @('-c', '-f', $source,
    '--exclude=./.git', '--exclude=./release', '--exclude=target', '--exclude=node_modules', '--exclude=dist',
    '-C', $repo, '.')
  Test-Command 'docker' @('rm', '-f', $container) | Out-Null
  $bootstrap = 'set -euo pipefail; tar -xf /tmp/source.tar -C /work; rm -f /tmp/source.tar; exec bash scripts/linux/build-in-container.sh'
  Invoke-Checked 'docker' @('create', '--platform', 'linux/amd64', '--name', $container,
    '-e', 'CI=true', '-e', "CARGO_BUILD_JOBS=$jobs",
    '-v', "$VolumePrefix-cargo-registry:/usr/local/cargo/registry",
    '-v', "$VolumePrefix-cargo-git:/usr/local/cargo/git",
    '-v', "$VolumePrefix-target:/work/target",
    '-v', "$VolumePrefix-pnpm-store:/pnpm-store",
    '-v', "$VolumePrefix-tauri-cache:/root/.cache/tauri",
    $Image, 'bash', '-c', $bootstrap) | Out-Null
  Invoke-Checked 'docker' @('cp', $source, "${container}:/tmp/source.tar")

  Write-Step 'Building (the first run compiles everything and takes a while; later runs reuse the caches)'
  & docker start --attach $container
  if ($LASTEXITCODE -ne 0) { throw "The build failed inside the container (exit code $LASTEXITCODE); see the log above." }

  New-Item -ItemType Directory -Force -Path $out | Out-Null
  Invoke-Checked 'docker' @('cp', "${container}:/out/.", $out)

  Write-Step "Done: release\$version\linux"
  Get-ChildItem -Path $out -File |
    Format-Table -AutoSize Name, @{ Label = 'Size (MB)'; Expression = { '{0:N1}' -f ($_.Length / 1MB) } }
}
finally {
  Test-Command 'docker' @('rm', '-f', $container) | Out-Null
  Remove-Item -Recurse -Force -Path $work -ErrorAction SilentlyContinue
  Pop-Location
}
