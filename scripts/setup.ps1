param([switch]$DependenciesOnly)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$revision = '7e4730f0559b16639bad57ebc3eb5d2bf8b58217'
$rune = Join-Path $root '.deps\rune'
if (-not (Test-Path -LiteralPath (Join-Path $rune '.git'))) {
    New-Item -ItemType Directory -Force $rune | Out-Null
    git -C $rune init
    if ($LASTEXITCODE -ne 0) { throw 'Could not initialize Rune checkout' }
    git -C $rune remote add origin https://github.com/anomalyco/rune.git
    if ($LASTEXITCODE -ne 0) { throw 'Could not configure Rune remote' }
}
$branchStatus = git -C $rune status --porcelain=v2 --branch --untracked-files=no
if ($LASTEXITCODE -ne 0) { throw 'Could not inspect Rune checkout' }
$head = ($branchStatus | Where-Object { $_ -like '# branch.oid *' }) -replace '^# branch.oid ', ''
if ($head -ne $revision) {
    git -C $rune fetch --depth 1 origin $revision
    if ($LASTEXITCODE -ne 0) { throw 'Could not fetch pinned Rune revision' }
    git -C $rune checkout --detach $revision
    if ($LASTEXITCODE -ne 0) { throw 'Could not check out pinned Rune revision' }
}
if ($DependenciesOnly) { return }
Push-Location $root
try {
    cargo build --locked
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
} finally { Pop-Location }
