<#
.SYNOPSIS
    Builds nztool_oar in release mode and generates a SHA256 checksum file,
    ready to drag-and-drop onto the GitHub Releases page alongside the .exe.

.DESCRIPTION
    Place this script in the project root (next to Cargo.toml) and run it
    from PowerShell. It will:
      1. Read the current version from Cargo.toml
      2. Warn you if it doesn't match the current git tag / if you have
         uncommitted changes (best-effort, skipped if git isn't installed)
      3. Run `cargo build --release`
      4. Compute the SHA256 hash of the resulting exe
      5. Write it to nztool_oar.exe.sha256 (64 hex chars, no trailing newline
         -- same format the app's checksum verifier expects)
      6. Copy both files into a clean .\dist folder for easy upload

.USAGE
    .\build_release.ps1
#>

$ErrorActionPreference = "Stop"
# In PowerShell 7.3+, native commands (like git) that exit non-zero are
# treated as terminating errors when $ErrorActionPreference = "Stop".
# We deliberately call git commands that are EXPECTED to fail sometimes
# (e.g. "no tag matches"), so disable that behavior here. This variable
# is simply ignored on older PowerShell versions (5.1), so it's safe.
$PSNativeCommandUseErrorActionPreference = $false

# --- locate Cargo.toml next to this script ---
$cargoToml = Join-Path $PSScriptRoot "Cargo.toml"
if (-not (Test-Path $cargoToml)) {
    Write-Error "Cargo.toml not found next to this script. Put build_release.ps1 in the project root."
    exit 1
}

# --- read version straight from Cargo.toml (no hardcoding here either) ---
$versionMatch = Select-String -Path $cargoToml -Pattern '^\s*version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $versionMatch) {
    Write-Error "Could not find a version = `"...`" line in Cargo.toml"
    exit 1
}
$version = $versionMatch.Matches[0].Groups[1].Value
Write-Host "==> Building nztool_oar v$version" -ForegroundColor Cyan

# --- best-effort git sanity checks (skipped silently if git isn't available) ---
# Wrapped in try/catch: these calls are allowed to "fail" (e.g. no tag yet)
# and must never abort the build because of it.
if (Get-Command git -ErrorAction SilentlyContinue) {
    Push-Location $PSScriptRoot
    try {
        $gitStatus = git status --porcelain 2>$null
        if ($gitStatus) {
            Write-Host "WARNING: uncommitted changes in the working tree. Consider committing before tagging a release." -ForegroundColor Yellow
        }
    } catch { }
    try {
        $currentTag = git describe --tags --exact-match 2>$null
        if ($currentTag -and $currentTag -ne "v$version") {
            Write-Host "WARNING: current git tag ('$currentTag') doesn't match Cargo.toml version ('v$version')." -ForegroundColor Yellow
        }
    } catch {
        # no tag on this commit yet -- expected, not an error, just skip the check
    }
    Pop-Location
}

# --- build ---
Push-Location $PSScriptRoot
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}

# --- locate the built exe ---
$exePath = Join-Path $PSScriptRoot "target\release\nztool_oar.exe"
if (-not (Test-Path $exePath)) {
    Write-Error "Build succeeded but exe not found at: $exePath"
    exit 1
}

# --- hash it (this MUST run on the final, stripped release binary) ---
$hash = (Get-FileHash $exePath -Algorithm SHA256).Hash.ToLower()
$shaPath = "$exePath.sha256"
Set-Content -Path $shaPath -Value $hash -NoNewline
Write-Host "==> SHA256: $hash" -ForegroundColor Green

# --- copy both files into dist\ for a clean, obvious upload target ---
$distDir = Join-Path $PSScriptRoot "dist"
New-Item -ItemType Directory -Force -Path $distDir | Out-Null
Copy-Item $exePath (Join-Path $distDir "nztool_oar.exe") -Force
Copy-Item $shaPath (Join-Path $distDir "nztool_oar.exe.sha256") -Force

Write-Host ""
Write-Host "==> Done. Files ready to upload are in:" -ForegroundColor Cyan
Write-Host "    $distDir" -ForegroundColor White
Write-Host ""
Write-Host "Next steps (GitHub Actions release):" -ForegroundColor Cyan
Write-Host "  1. Commit and push main to origin and prod"
Write-Host "  2. git tag v$version"
Write-Host "  3. git push prod v$version"
Write-Host "     -> Actions builds nztool_oar.exe + nztool_oar.exe.sha256 and publishes the release"
Write-Host ""
Write-Host "Manual upload (optional):" -ForegroundColor Cyan
Write-Host "  Drag BOTH files from '$distDir' into the GitHub Release assets"
Write-Host ""

# open the dist folder in Explorer for convenience
Invoke-Item $distDir
