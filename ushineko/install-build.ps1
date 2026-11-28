# Installs a CI build of the fork on Windows (.github/workflows/ushineko-builds.yml):
#   install-build.ps1 [branch]    the latest build of ushineko/<branch> (default
#                                 nested-tabs), its rolling prerelease build-<branch>
#   install-build.ps1 0.1.18-ushineko.1   that fork version's release (fork-v<version>)
# The exe goes where the release installer puts it ($env:LOCALAPPDATA\Programs\
# herdr-app). A running herdr-app.exe can't be overwritten but can be renamed: it
# becomes herdr-app.exe.old, and the next start runs the new one. Quit and reopen
# Herdr afterwards. Public downloads: no gh login needed.
param([string]$Ref = "nested-tabs")
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$tag = if ($Ref -match '^v?[0-9]') { "fork-v" + ($Ref -replace '^v', '') } else { "build-" + ($Ref -replace '/', '-') }
$asset = "herdr-app-windows-x86_64.zip"
$url = "https://github.com/ushineko/herdr-app/releases/download/$tag/$asset"
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("herdr-build-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
  Write-Output "Downloading $url"
  Invoke-WebRequest -Uri $url -OutFile (Join-Path $tmp $asset) -UseBasicParsing
  Expand-Archive -Path (Join-Path $tmp $asset) -DestinationPath $tmp -Force
  $new = Join-Path $tmp "herdr-app.exe"
  & $new --version

  $dir = Join-Path $env:LOCALAPPDATA "Programs\herdr-app"
  New-Item -ItemType Directory -Force -Path $dir | Out-Null
  $exe = Join-Path $dir "herdr-app.exe"
  $old = "$exe.old"
  if (Test-Path $old) { Remove-Item $old -Force -ErrorAction SilentlyContinue }
  if (Test-Path $exe) { Rename-Item $exe "herdr-app.exe.old" }
  Copy-Item $new $exe
  Write-Output "Installed $exe. Quit and reopen Herdr to use it."
} finally {
  Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
