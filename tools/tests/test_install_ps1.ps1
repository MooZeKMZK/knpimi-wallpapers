param(
    [Parameter(Mandatory = $true)]
    [string]$BinaryPath
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Assert-True {
    param(
        [bool]$Condition,
        [string]$Message
    )
    if (-not $Condition) {
        throw "Assertion failed: $Message"
    }
}

function Get-RegistryValueSnapshot {
    param(
        [string]$SubKey,
        [string]$Name
    )
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($SubKey, $false)
    if ($null -eq $key) {
        return @{ Exists = $false; Value = $null; Kind = $null }
    }
    try {
        if (@($key.GetValueNames()) -notcontains $Name) {
            return @{ Exists = $false; Value = $null; Kind = $null }
        }
        $val = $key.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $kind = $key.GetValueKind($Name)
        return @{ Exists = $true; Value = $val; Kind = $kind }
    } finally {
        $key.Close()
    }
}

function Restore-RegistryValueSnapshot {
    param(
        [string]$SubKey,
        [string]$Name,
        [hashtable]$Snapshot
    )
    if ($Snapshot.Exists) {
        $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($SubKey)
        try {
            $key.SetValue($Name, $Snapshot.Value, $Snapshot.Kind)
        } finally {
            $key.Close()
        }
    } else {
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($SubKey, $true)
        if ($null -ne $key) {
            try {
                if (@($key.GetValueNames()) -contains $Name) {
                    $key.DeleteValue($Name, $false)
                }
            } finally {
                $key.Close()
            }
        }
    }
}

function Get-RegistryKeySnapshot {
    param([string]$SubKey)
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($SubKey, $false)
    if ($null -eq $key) {
        return @{ Exists = $false; Entries = @() }
    }
    try {
        $entries = New-Object 'System.Collections.Generic.List[hashtable]'
        foreach ($name in @($key.GetValueNames())) {
            $val = $key.GetValue($name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            $kind = $key.GetValueKind($name)
            $entries.Add(@{ Name = $name; Value = $val; Kind = $kind })
        }
        return @{ Exists = $true; Entries = $entries.ToArray() }
    } finally {
        $key.Close()
    }
}

function Restore-RegistryKeySnapshot {
    param(
        [string]$SubKey,
        [hashtable]$Snapshot
    )
    $psPath = 'HKCU:\' + $SubKey
    if (Test-Path -LiteralPath $psPath) {
        Remove-Item -LiteralPath $psPath -Recurse -Force
    }
    if ($Snapshot.Exists) {
        $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($SubKey)
        try {
            foreach ($entry in @($Snapshot.Entries)) {
                $key.SetValue($entry.Name, $entry.Value, $entry.Kind)
            }
        } finally {
            $key.Close()
        }
    }
}

function Start-LocalHttpServer {
    param([string]$RootDir)
    $listener = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    $port = ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port
    $shared = [hashtable]::Synchronized(@{
        Stop = $false
        Root = [System.IO.Path]::GetFullPath($RootDir)
    })

    $runspace = [runspacefactory]::CreateRunspace()
    $runspace.Open()
    $ps = [powershell]::Create()
    $ps.Runspace = $runspace
    [void]$ps.AddScript({
        param($Listener, $State)
        while (-not $State.Stop) {
            $client = $null
            try {
                $client = $Listener.AcceptTcpClient()
            } catch {
                if ($State.Stop) {
                    break
                }
                continue
            }

            $stream = $null
            try {
                $stream = $client.GetStream()
                $reader = New-Object System.IO.StreamReader($stream, [System.Text.Encoding]::ASCII, $false, 1024, $true)
                $requestLine = $reader.ReadLine()
                if ([string]::IsNullOrEmpty($requestLine)) {
                    continue
                }
                while ($true) {
                    $headerLine = $reader.ReadLine()
                    if ([string]::IsNullOrEmpty($headerLine)) {
                        break
                    }
                }

                $parts = $requestLine -split ' '
                $rawPath = if ($parts.Count -ge 2) { $parts[1] } else { '/' }
                $cleanPath = ($rawPath -split '\?')[0].TrimStart('/')
                if ($cleanPath.Contains('..')) {
                    $respHeader = [System.Text.Encoding]::ASCII.GetBytes("HTTP/1.1 403 Forbidden`r`nContent-Length: 0`r`nConnection: close`r`n`r`n")
                    $stream.Write($respHeader, 0, $respHeader.Length)
                    $stream.Flush()
                    continue
                }

                $relPath = $cleanPath -replace '/', '\'
                $fullPath = [System.IO.Path]::GetFullPath((Join-Path $State.Root $relPath))
                $rootPrefix = $State.Root.TrimEnd('\') + '\'
                if (-not $fullPath.StartsWith($rootPrefix, [System.StringComparison]::OrdinalIgnoreCase) -or -not (Test-Path -LiteralPath $fullPath -PathType Leaf)) {
                    $respHeader = [System.Text.Encoding]::ASCII.GetBytes("HTTP/1.1 404 Not Found`r`nContent-Length: 0`r`nConnection: close`r`n`r`n")
                    $stream.Write($respHeader, 0, $respHeader.Length)
                    $stream.Flush()
                    continue
                }

                $bodyBytes = [System.IO.File]::ReadAllBytes($fullPath)
                $contentType = if ($fullPath.EndsWith('.txt', [System.StringComparison]::OrdinalIgnoreCase)) { 'text/plain; charset=utf-8' } else { 'application/octet-stream' }
                $headerText = "HTTP/1.1 200 OK`r`nContent-Type: $contentType`r`nContent-Length: $($bodyBytes.Length)`r`nConnection: close`r`n`r`n"
                $respHeader = [System.Text.Encoding]::ASCII.GetBytes($headerText)
                $stream.Write($respHeader, 0, $respHeader.Length)
                $stream.Write($bodyBytes, 0, $bodyBytes.Length)
                $stream.Flush()
            } catch {
                # Ignore per-connection errors during test shutdown.
            } finally {
                if ($null -ne $stream) {
                    $stream.Close()
                }
                if ($null -ne $client) {
                    $client.Close()
                }
            }
        }
    }).AddArgument($listener).AddArgument($shared)

    $asyncResult = $ps.BeginInvoke()
    return @{
        Port = $port
        Listener = $listener
        State = $shared
        PowerShell = $ps
        Runspace = $runspace
        AsyncResult = $asyncResult
    }
}

function Stop-LocalHttpServer {
    param([hashtable]$Server)
    if ($null -eq $Server) {
        return
    }
    $Server.State.Stop = $true
    try {
        $Server.Listener.Stop()
    } catch {}
    try {
        [void]$Server.PowerShell.EndInvoke($Server.AsyncResult)
    } catch {}
    $Server.PowerShell.Dispose()
    $Server.Runspace.Close()
    $Server.Runspace.Dispose()
}

Assert-True (Test-Path -LiteralPath $BinaryPath -PathType Leaf) "BinaryPath does not exist: $BinaryPath"
$resolvedBinaryPath = (Resolve-Path -LiteralPath $BinaryPath).ProviderPath
$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).ProviderPath
$installScript = Join-Path $repoRoot 'install.ps1'
Assert-True (Test-Path -LiteralPath $installScript -PathType Leaf) "install.ps1 not found at $installScript"

$runSubKey = 'Software\Microsoft\Windows\CurrentVersion\Run'
$uninstallSubKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper'
$configDir = Join-Path $env:APPDATA 'swirl-wallpaper'
$configPath = Join-Path $configDir 'config.toml'
$shortcutPath = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Swirl Wallpaper.lnk'

$origLocation = (Get-Location).ProviderPath
$origBaseUrl = [Environment]::GetEnvironmentVariable('SWIRL_RELEASE_BASE_URL')
$origProcessPath = $env:PATH
$origEnvPathSnap = Get-RegistryValueSnapshot -SubKey 'Environment' -Name 'Path'
$origRunSnap = Get-RegistryValueSnapshot -SubKey $runSubKey -Name 'SwirlWallpaper'
$origUninstallSnap = Get-RegistryKeySnapshot -SubKey $uninstallSubKey
$hadConfigDir = Test-Path -LiteralPath $configDir
$hadConfigFile = Test-Path -LiteralPath $configPath
$origConfigBytes = if ($hadConfigFile) { [System.IO.File]::ReadAllBytes($configPath) } else { $null }
$hadShortcut = Test-Path -LiteralPath $shortcutPath
$origShortcutBytes = if ($hadShortcut) { [System.IO.File]::ReadAllBytes($shortcutPath) } else { $null }

$tmp = Join-Path $env:TEMP ('swirl-install-test-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp -Force | Out-Null
$httpServer = $null

try {
    # --- Case 1: AST syntax parse ---
    Write-Host 'Case 1: AST syntax parse of install.ps1'
    $tokens = $null
    $parseErrors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($installScript, [ref]$tokens, [ref]$parseErrors)
    Assert-True (@($parseErrors).Count -eq 0) "install.ps1 had AST parse errors: $($parseErrors -join '; ')"

    # --- Case 2: Local install into path with spaces + REG_EXPAND_SZ + config preservation + repeated session run ---
    Write-Host 'Case 2: Local install (spaces, REG_EXPAND_SZ, config preservation, repeated session, offline uninstall)'
    $sentinelSegment = '%SWIRL_TEST_VAR%\bin'
    $envKey = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    try {
        $existingRaw = [string]$envKey.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $seededPath = if ([string]::IsNullOrWhiteSpace($existingRaw)) { $sentinelSegment } else { "$existingRaw;$sentinelSegment" }
        $envKey.SetValue('Path', $seededPath, [Microsoft.Win32.RegistryValueKind]::ExpandString)
    } finally {
        $envKey.Close()
    }

    New-Item -ItemType Directory -Path $configDir -Force | Out-Null
    $sentinelConfig = "# swirl-test-sentinel`npalette_preset = `"cybersec`"`n"
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($configPath, $sentinelConfig, $utf8NoBom)

    $spaceInstallDir = Join-Path $tmp 'Swirl Test Dir'
    $installedExe = Join-Path $spaceInstallDir 'swirl-wallpaper.exe'
    $uninstallPs1 = Join-Path $spaceInstallDir 'uninstall.ps1'

    & $installScript -BinaryPath $BinaryPath -InstallDir $spaceInstallDir -NoStart

    Assert-True (Test-Path -LiteralPath $installedExe -PathType Leaf) 'Installed swirl-wallpaper.exe missing'
    Assert-True (Test-Path -LiteralPath $uninstallPs1 -PathType Leaf) 'Generated uninstall.ps1 missing'

    $showOut = Join-Path $tmp 'show.out'
    $showErr = Join-Path $tmp 'show.err'
    $showProc = Start-Process -FilePath $installedExe -ArgumentList @('show') -RedirectStandardOutput $showOut -RedirectStandardError $showErr -WindowStyle Hidden -Wait -PassThru
    $showErrText = if (Test-Path -LiteralPath $showErr) { [System.IO.File]::ReadAllText($showErr) } else { '' }
    Assert-True ($showProc.ExitCode -eq 0) "swirl-wallpaper.exe show exited with code $($showProc.ExitCode): $showErrText"

    $uTokens = $null
    $uErrors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($uninstallPs1, [ref]$uTokens, [ref]$uErrors)
    Assert-True (@($uErrors).Count -eq 0) "Generated uninstall.ps1 had AST parse errors: $($uErrors -join '; ')"

    $afterPathSnap = Get-RegistryValueSnapshot -SubKey 'Environment' -Name 'Path'
    Assert-True ($afterPathSnap.Exists) 'HKCU\Environment\Path missing after install'
    Assert-True ($afterPathSnap.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) "Expected ExpandString, got $($afterPathSnap.Kind)"
    $afterSegments = @([string]$afterPathSnap.Value -split ';' | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    Assert-True (@($afterSegments | Where-Object { $_ -ceq $sentinelSegment }).Count -eq 1) "Sentinel $sentinelSegment was expanded or altered in Path: $($afterPathSnap.Value)"
    Assert-True (@($afterSegments | Where-Object { [string]::Equals($_.TrimEnd('\'), $spaceInstallDir.TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase) }).Count -eq 1) "Expected install dir exactly once in Path: $($afterPathSnap.Value)"

    Assert-True (Test-Path -LiteralPath $shortcutPath -PathType Leaf) 'Start Menu shortcut missing'

    $uninstallKeySnap = Get-RegistryValueSnapshot -SubKey $uninstallSubKey -Name 'UninstallString'
    Assert-True ($uninstallKeySnap.Exists) 'UninstallString registry value missing'
    Assert-True (([string]$uninstallKeySnap.Value).Contains("`"$uninstallPs1`"")) "Unexpected UninstallString: $($uninstallKeySnap.Value)"

    $runKeySnap = Get-RegistryValueSnapshot -SubKey $runSubKey -Name 'SwirlWallpaper'
    Assert-True ($runKeySnap.Exists) 'Run\SwirlWallpaper registry value missing'
    Assert-True ([string]$runKeySnap.Value -ceq "`"$installedExe`"") "Unexpected Run value: $($runKeySnap.Value)"

    Assert-True ([System.IO.File]::ReadAllText($configPath) -ceq $sentinelConfig) 'Custom config.toml was modified by install'

    # Re-run in the same PowerShell session (checks Add-Type guard, PATH dedup, config preservation).
    & $installScript -BinaryPath $BinaryPath -InstallDir $spaceInstallDir -NoStart
    $repeatPathSnap = Get-RegistryValueSnapshot -SubKey 'Environment' -Name 'Path'
    $repeatSegments = @([string]$repeatPathSnap.Value -split ';' | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    Assert-True (@($repeatSegments | Where-Object { $_ -ceq $sentinelSegment }).Count -eq 1) 'Sentinel altered on repeated install'
    Assert-True (@($repeatSegments | Where-Object { [string]::Equals($_.TrimEnd('\'), $spaceInstallDir.TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase) }).Count -eq 1) 'Duplicate PATH entry added on repeated install'
    Assert-True ([System.IO.File]::ReadAllText($configPath) -ceq $sentinelConfig) 'Custom config.toml was modified on repeated install'

    # Run offline uninstall.ps1 from inside InstallDir to prove Set-Location works before removal.
    Set-Location -LiteralPath $spaceInstallDir
    & $uninstallPs1

    Assert-True (-not (Test-Path -LiteralPath $spaceInstallDir)) 'Install directory was not removed by uninstall.ps1'
    Assert-True (-not (Get-RegistryValueSnapshot -SubKey $runSubKey -Name 'SwirlWallpaper').Exists) 'Run\SwirlWallpaper was not removed'
    Assert-True (-not (Get-RegistryKeySnapshot -SubKey $uninstallSubKey).Exists) 'Uninstall registry key was not removed'
    Assert-True (-not (Test-Path -LiteralPath $shortcutPath)) 'Start Menu shortcut was not removed'

    $postUninstallPathSnap = Get-RegistryValueSnapshot -SubKey 'Environment' -Name 'Path'
    Assert-True ($postUninstallPathSnap.Exists -and $postUninstallPathSnap.Kind -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) 'Path kind changed on uninstall'
    $postSegments = @([string]$postUninstallPathSnap.Value -split ';' | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    Assert-True (@($postSegments | Where-Object { $_ -ceq $sentinelSegment }).Count -eq 1) 'Sentinel was lost or expanded on uninstall'
    Assert-True (@($postSegments | Where-Object { [string]::Equals($_.TrimEnd('\'), $spaceInstallDir.TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase) }).Count -eq 0) 'Install dir remained in Path after uninstall'
    Assert-True ([System.IO.File]::ReadAllText($configPath) -ceq $sentinelConfig) 'Custom config.toml was not preserved by uninstall.ps1'

    # --- Case 3: Mocked remote HTTP install via in-memory scriptblock, SHA-256 mismatch, invalid -Version ---
    Write-Host 'Case 3: Mocked remote HTTP install, SHA-256 mismatch rejection, invalid -Version rejection'
    $mockRoot = Join-Path $tmp 'http-root'
    $latestDir = Join-Path $mockRoot 'releases\latest\download'
    $tagDir = Join-Path $mockRoot 'releases\download\v9.9.9'
    New-Item -ItemType Directory -Path $latestDir -Force | Out-Null
    New-Item -ItemType Directory -Path $tagDir -Force | Out-Null

    $assetName = 'swirl-wallpaper-v9.9.9-windows-x86_64.exe'
    Copy-Item -LiteralPath $resolvedBinaryPath -Destination (Join-Path $tagDir $assetName) -Force
    $expectedHash = (Get-FileHash -LiteralPath $resolvedBinaryPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $sumsFile = Join-Path $latestDir 'SHA256SUMS.txt'

    $httpServer = Start-LocalHttpServer -RootDir $mockRoot
    [Environment]::SetEnvironmentVariable('SWIRL_RELEASE_BASE_URL', "http://127.0.0.1:$($httpServer.Port)")

    # 3a: invalid -Version must be rejected cleanly.
    $invalidThrew = $false
    try {
        & $installScript -Version '../evil' -InstallDir (Join-Path $tmp 'InvalidVerDir') -NoStart
    } catch {
        $invalidThrew = $_.Exception.Message -match 'Invalid version tag'
    }
    Assert-True $invalidThrew 'Expected invalid -Version "../evil" to throw'

    # 3b: tampered SHA256SUMS.txt must fail without overwriting existing install.
    $badDir = Join-Path $tmp 'BadDir'
    New-Item -ItemType Directory -Path $badDir -Force | Out-Null
    $badSentinelFile = Join-Path $badDir 'swirl-wallpaper.exe'
    [System.IO.File]::WriteAllText($badSentinelFile, 'sentinel-content', $utf8NoBom)
    $wrongHash = '0' * 64
    [System.IO.File]::WriteAllText($sumsFile, "$wrongHash  $assetName`n", $utf8NoBom)

    $mismatchThrew = $false
    try {
        & $installScript -InstallDir $badDir -NoStart
    } catch {
        $mismatchThrew = $_.Exception.Message.ToLowerInvariant() -match 'mismatch'
    }
    Assert-True $mismatchThrew 'Expected SHA-256 mismatch to throw'
    Assert-True ([System.IO.File]::ReadAllText($badSentinelFile) -ceq 'sentinel-content') 'Existing binary was modified despite SHA-256 mismatch'

    # 3c: valid SHA256SUMS.txt + in-memory execution.
    [System.IO.File]::WriteAllText($sumsFile, "$expectedHash  $assetName`n", $utf8NoBom)
    $remoteInstallDir = Join-Path $tmp 'Remote Dir'
    $scriptText = Get-Content -Raw -LiteralPath $installScript
    & ([scriptblock]::Create($scriptText)) -InstallDir $remoteInstallDir -NoStart

    $remoteExe = Join-Path $remoteInstallDir 'swirl-wallpaper.exe'
    $remoteUninstall = Join-Path $remoteInstallDir 'uninstall.ps1'
    Assert-True (Test-Path -LiteralPath $remoteExe -PathType Leaf) 'Remote installed swirl-wallpaper.exe missing'
    $actualRemoteHash = (Get-FileHash -LiteralPath $remoteExe -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-True ($actualRemoteHash -ceq $expectedHash) "Installed remote exe hash mismatch: $actualRemoteHash != $expectedHash"
    Assert-True (Test-Path -LiteralPath $remoteUninstall -PathType Leaf) 'Remote uninstall.ps1 missing'

    & $remoteUninstall
    Assert-True (-not (Test-Path -LiteralPath $remoteInstallDir)) 'Remote install dir was not removed by uninstall.ps1'

    # --- Case 4: Non-ASCII Polish directory path + UTF-8 BOM + caller cwd preservation ---
    Write-Host 'Case 4: Non-ASCII Polish install directory, UTF-8 BOM, and offline uninstall'
    $polishName = 'Swirl ' + ([char]0x0141) + ([char]0x00F3) + 'd' + ([char]0x017A) + ' Dir'
    $unicodeInstallDir = Join-Path $tmp $polishName
    $unicodeExe = Join-Path $unicodeInstallDir 'swirl-wallpaper.exe'
    $unicodeUninstall = Join-Path $unicodeInstallDir 'uninstall.ps1'

    & $installScript -BinaryPath $BinaryPath -InstallDir $unicodeInstallDir -NoStart
    Assert-True (Test-Path -LiteralPath $unicodeExe -PathType Leaf) 'Unicode-path swirl-wallpaper.exe missing'
    Assert-True (Test-Path -LiteralPath $unicodeUninstall -PathType Leaf) 'Unicode-path uninstall.ps1 missing'

    $uBytes = [System.IO.File]::ReadAllBytes($unicodeUninstall)
    Assert-True ($uBytes.Length -ge 3 -and $uBytes[0] -eq 0xEF -and $uBytes[1] -eq 0xBB -and $uBytes[2] -eq 0xBF) 'Generated uninstall.ps1 must start with UTF-8 BOM'

    $uUniTokens = $null
    $uUniErrors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($unicodeUninstall, [ref]$uUniTokens, [ref]$uUniErrors)
    Assert-True (@($uUniErrors).Count -eq 0) "Unicode uninstall.ps1 had AST parse errors: $($uUniErrors -join '; ')"

    $outsideDir = Join-Path $tmp 'outside-cwd'
    New-Item -ItemType Directory -Path $outsideDir -Force | Out-Null
    Set-Location -LiteralPath $outsideDir
    & $unicodeUninstall
    Assert-True ([string]::Equals((Get-Location).ProviderPath.TrimEnd('\'), $outsideDir.TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase)) "uninstall.ps1 changed caller cwd unexpectedly: $((Get-Location).ProviderPath)"
    Assert-True (-not (Test-Path -LiteralPath $unicodeInstallDir)) 'Unicode install directory was not removed by uninstall.ps1'

    Write-Host 'All install.ps1 tests passed.'
} finally {
    Stop-LocalHttpServer -Server $httpServer

    if (Test-Path -LiteralPath $origLocation) {
        Set-Location -LiteralPath $origLocation
    }

    [Environment]::SetEnvironmentVariable('SWIRL_RELEASE_BASE_URL', $origBaseUrl)
    $env:PATH = $origProcessPath

    Restore-RegistryValueSnapshot -SubKey 'Environment' -Name 'Path' -Snapshot $origEnvPathSnap
    Restore-RegistryValueSnapshot -SubKey $runSubKey -Name 'SwirlWallpaper' -Snapshot $origRunSnap
    Restore-RegistryKeySnapshot -SubKey $uninstallSubKey -Snapshot $origUninstallSnap

    if ($hadConfigFile) {
        New-Item -ItemType Directory -Path $configDir -Force | Out-Null
        [System.IO.File]::WriteAllBytes($configPath, $origConfigBytes)
    } else {
        if (Test-Path -LiteralPath $configPath) {
            Remove-Item -LiteralPath $configPath -Force -ErrorAction SilentlyContinue
        }
        if (-not $hadConfigDir -and (Test-Path -LiteralPath $configDir)) {
            $remainingCfg = @(Get-ChildItem -LiteralPath $configDir -Force -ErrorAction SilentlyContinue)
            if ($remainingCfg.Count -eq 0) {
                Remove-Item -LiteralPath $configDir -Force -ErrorAction SilentlyContinue
            }
        }
    }

    if ($hadShortcut) {
        $scDir = Split-Path -Path $shortcutPath -Parent
        New-Item -ItemType Directory -Path $scDir -Force | Out-Null
        [System.IO.File]::WriteAllBytes($shortcutPath, $origShortcutBytes)
    } elseif (Test-Path -LiteralPath $shortcutPath) {
        Remove-Item -LiteralPath $shortcutPath -Force -ErrorAction SilentlyContinue
    }

    if (Test-Path -LiteralPath $tmp) {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
}
