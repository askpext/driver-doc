$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$entities = @{}
Get-CimInstance Win32_PnPEntity | ForEach-Object { $entities[$_.DeviceID] = $_ }
$drivers = @(Get-CimInstance Win32_PnPSignedDriver | ForEach-Object {
    $entity = $entities[$_.DeviceID]
    [pscustomobject]@{
        id = [string]$_.DeviceID
        name = if ($_.DeviceName) { [string]$_.DeviceName } else { [string]$_.DeviceID }
        class = [string]$_.DeviceClass
        provider = [string]$_.DriverProviderName
        version = [string]$_.DriverVersion
        date = if ($_.DriverDate) { $_.DriverDate.ToString('yyyy-MM-dd') } else { '' }
        inf = [string]$_.InfName
        signed = [bool]$_.IsSigned
        problem = if ($null -ne $entity.ConfigManagerErrorCode) { [int]$entity.ConfigManagerErrorCode } else { $null }
    }
})
[pscustomobject]@{
    computer = [Environment]::MachineName
    captured_at = [DateTimeOffset]::Now.ToString('yyyy-MM-dd HH:mm:ss zzz')
    drivers = $drivers
} | ConvertTo-Json -Depth 4 -Compress
