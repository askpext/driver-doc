param([Parameter(Mandatory)][string]$InstallerPath)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Installer smoke tests run only on disposable GitHub-hosted runners.'
}
$package = (Resolve-Path -LiteralPath $InstallerPath).Path
$smokeRoot = Join-Path ([IO.Path]::GetTempPath()) ('nook-msi-' + [guid]::NewGuid().ToString('N'))
$install = Join-Path $smokeRoot 'app'
New-Item -ItemType Directory -Path $smokeRoot | Out-Null
if ($env:GITHUB_ENV) { "NOOK_MSI_LOGS=$smokeRoot" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8 }
$shortcut = Join-Path ([Environment]::GetFolderPath('StartMenu')) 'Programs\Nook\Nook.lnk'
function Invoke-Msi([string]$Operation, [string]$Log) {
    $arguments = @($Operation, ('"' + $package + '"'), '/qn', '/norestart', '/L*v', ('"' + $Log + '"'))
    if ($Operation -eq '/i') { $arguments += ('INSTALLFOLDER="' + $install + '"') }
    $result = Start-Process -FilePath msiexec.exe -ArgumentList $arguments -Wait -PassThru -WindowStyle Hidden
    if ($result.ExitCode -notin @(0, 3010)) { throw "MSI $Operation failed: $($result.ExitCode). See $Log" }
}
try {
    Invoke-Msi '/i' (Join-Path $smokeRoot 'install.log')
    foreach ($name in @('Nook.exe', 'README.txt', 'THIRD_PARTY_NOTICES.txt')) {
        if (-not (Test-Path -LiteralPath (Join-Path $install $name))) { throw "MSI did not install $name" }
    }
    if (-not (Test-Path -LiteralPath $shortcut)) { throw 'MSI did not create its Start-menu shortcut' }
} finally {
    # This script is for a disposable CI runner, never the developer's installed app.
    Invoke-Msi '/x' (Join-Path $smokeRoot 'uninstall.log')
    Write-Output "Installer smoke logs: $smokeRoot"
}
foreach ($name in @('Nook.exe', 'README.txt', 'THIRD_PARTY_NOTICES.txt')) {
    if (Test-Path -LiteralPath (Join-Path $install $name)) { throw "Uninstall left $name behind" }
}
if (Test-Path -LiteralPath $shortcut) { throw 'Uninstall left its Start-menu shortcut behind' }
Write-Output 'MSI installation, shortcut, and uninstall checks passed.'
