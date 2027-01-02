<#
.SYNOPSIS
    Installs or uninstalls swirl-wallpaper for the current Windows user.
.DESCRIPTION
    Downloads the verified Windows x86_64 release binary from GitHub Releases
    (or uses -BinaryPath), stops any running daemon gracefully, installs into
    %LOCALAPPDATA%\Programs\swirl-wallpaper by default, configures optional user
    PATH, Start Menu shortcut, Apps & Features uninstall entry, HKCU Run
    autostart, generates an offline uninstall.ps1, and launches the daemon.
#>
param(
    [string]$Version = '',
    [string]$InstallDir = '',
    [string]$BinaryPath = '',
    [switch]$NoStart,
    [switch]$NoAutostart,
    [switch]$NoPath,
    [switch]$NoShortcut,
    [switch]$NoUninstallEntry,
    [switch]$Uninstall,
    [switch]$Purge
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$DefaultReleaseBaseUrl = 'https://github.com/MooZeKMZK/knpimi-wallpapers'
$RunRegSubKey = 'Software\Microsoft\Windows\CurrentVersion\Run'
$RunValueName = 'SwirlWallpaper'
$UninstallRegSubKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper'
$RunRegPath = 'HKCU:\' + $RunRegSubKey
$UninstallRegPath = 'HKCU:\' + $UninstallRegSubKey
$ShortcutFileName = 'Swirl Wallpaper.lnk'

function Resolve-SwirlFullPath {
    param([string]$PathValue)
    $candidate = $PathValue
    if (-not [System.IO.Path]::IsPathRooted($candidate)) {
        $candidate = Join-Path (Get-Location).ProviderPath $candidate
    }
    $full = [System.IO.Path]::GetFullPath($candidate)
    if ($full -notmatch '^[A-Za-z]:\\$') {
        $full = $full.TrimEnd('\')
    }
    return $full
}

function Assert-SwirlValidVersionTag {
    param([string]$Tag)
    if ([string]::IsNullOrEmpty($Tag)) {
        return
    }
    if ($Tag -notmatch '^[A-Za-z0-9._-]+$' -or $Tag -eq '.' -or $Tag.Contains('..')) {
        throw "Invalid version tag '$Tag'. Allowed characters: letters, digits, '.', '_', '-' (no '.' or '..' traversal)."
    }
}

function Get-SwirlNativeMethodsSource {
    return @'
using System;
using System.Runtime.InteropServices;

namespace SwirlWallpaper {
    public static class NativeMethods {
        public const uint WM_CLOSE = 0x0010;
        public const uint WM_SETTINGCHANGE = 0x001A;
        public const uint SMTO_ABORTIFHUNG = 0x0002;
        public static readonly IntPtr HWND_BROADCAST = new IntPtr(0xFFFF);

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        public static extern IntPtr FindWindowW(string lpClassName, string lpWindowName);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        public static extern bool PostMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        public static extern IntPtr SendMessageTimeoutW(
            IntPtr hWnd,
            uint Msg,
            UIntPtr wParam,
            string lParam,
            uint fuFlags,
            uint uTimeout,
            out UIntPtr lpdwResult
        );
    }
}
'@
}

function Initialize-SwirlNativeMethods {
    if (-not ('SwirlWallpaper.NativeMethods' -as [type])) {
        Add-Type -TypeDefinition (Get-SwirlNativeMethodsSource)
    }
}

function Stop-SwirlWallpaperDaemon {
    param([string]$TargetExePath)
    Initialize-SwirlNativeMethods

    $controlWindowClass = 'SwirlWallpaperControlClass'
    $fullTargetPath = [System.IO.Path]::GetFullPath($TargetExePath)
    $trackedPids = New-Object 'System.Collections.Generic.HashSet[int]'

    $hwnd = [SwirlWallpaper.NativeMethods]::FindWindowW($controlWindowClass, $null)
    if ($hwnd -ne [IntPtr]::Zero) {
        [uint32]$windowPid = 0
        [void][SwirlWallpaper.NativeMethods]::GetWindowThreadProcessId($hwnd, [ref]$windowPid)
        if ($windowPid -gt 0) {
            [void]$trackedPids.Add([int]$windowPid)
        }
        [void][SwirlWallpaper.NativeMethods]::PostMessageW(
            $hwnd,
            [SwirlWallpaper.NativeMethods]::WM_CLOSE,
            [IntPtr]::Zero,
            [IntPtr]::Zero
        )
    }

    $namedProcs = @(Get-Process -Name 'swirl-wallpaper' -ErrorAction SilentlyContinue)
    foreach ($proc in $namedProcs) {
        $fullProcPath = $null
        try {
            if (-not [string]::IsNullOrEmpty($proc.Path)) {
                $fullProcPath = [System.IO.Path]::GetFullPath($proc.Path)
            }
        } catch {
            $fullProcPath = $null
        }
        if (-not [string]::IsNullOrEmpty($fullProcPath) -and [string]::Equals($fullProcPath, $fullTargetPath, [System.StringComparison]::OrdinalIgnoreCase)) {
            [void]$trackedPids.Add($proc.Id)
        }
    }

    if ($trackedPids.Count -eq 0) {
        return
    }

    $deadline = [DateTime]::UtcNow.AddMilliseconds(3000)
    while ([DateTime]::UtcNow -lt $deadline) {
        $alive = New-Object 'System.Collections.Generic.List[int]'
        foreach ($procId in $trackedPids) {
            $still = Get-Process -Id $procId -ErrorAction SilentlyContinue
            if ($null -ne $still) {
                $alive.Add($procId)
            }
        }
        if ($alive.Count -eq 0) {
            return
        }
        Start-Sleep -Milliseconds 100
    }

    $forceStopped = $false
    foreach ($procId in $trackedPids) {
        $still = Get-Process -Id $procId -ErrorAction SilentlyContinue
        if ($null -ne $still) {
            try {
                Stop-Process -Id $procId -Force -ErrorAction Stop
                $forceStopped = $true
            } catch {
                # Process may have exited between check and Stop-Process.
            }
        }
    }

    if ($forceStopped) {
        $killDeadline = [DateTime]::UtcNow.AddMilliseconds(1000)
        while ([DateTime]::UtcNow -lt $killDeadline) {
            $remaining = 0
            foreach ($procId in $trackedPids) {
                if ($null -ne (Get-Process -Id $procId -ErrorAction SilentlyContinue)) {
                    $remaining++
                }
            }
            if ($remaining -eq 0) {
                break
            }
            Start-Sleep -Milliseconds 50
        }
    }
}

function Update-UserPath {
    param(
        [string]$Dir,
        [bool]$Add
    )
    Initialize-SwirlNativeMethods

    $envKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    if ($null -eq $envKey) {
        $envKey = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
    }

    $changedRegistry = $false
    try {
        $valueNames = @($envKey.GetValueNames())
        $hasPathValue = $valueNames -contains 'Path'
        $rawPath = [string]$envKey.GetValue(
            'Path',
            '',
            [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames
        )
        $valueKind = [Microsoft.Win32.RegistryValueKind]::ExpandString
        if ($hasPathValue) {
            $existingKind = $envKey.GetValueKind('Path')
            if ($existingKind -eq [Microsoft.Win32.RegistryValueKind]::String -and $rawPath -notmatch '%') {
                $valueKind = [Microsoft.Win32.RegistryValueKind]::String
            }
        }

        $normalizedTarget = $Dir.Trim().TrimEnd('\')
        $segments = New-Object 'System.Collections.Generic.List[string]'
        $found = $false
        foreach ($part in ($rawPath -split ';')) {
            if ([string]::IsNullOrWhiteSpace($part)) {
                continue
            }
            $normalizedPart = $part.Trim().TrimEnd('\')
            if ([string]::Equals($normalizedPart, $normalizedTarget, [System.StringComparison]::OrdinalIgnoreCase)) {
                if ($Add -and -not $found) {
                    $segments.Add($part)
                    $found = $true
                }
                continue
            }
            $segments.Add($part)
        }
        if ($Add -and -not $found) {
            $segments.Add($Dir)
        }

        $newRawPath = $segments.ToArray() -join ';'
        if ($newRawPath -cne $rawPath) {
            $envKey.SetValue('Path', $newRawPath, $valueKind)
            $changedRegistry = $true
        }
    } finally {
        if ($null -ne $envKey) {
            $envKey.Close()
        }
    }

    $currentProcessPath = [string]$env:PATH
    $normalizedTargetProc = $Dir.Trim().TrimEnd('\')
    $procSegments = New-Object 'System.Collections.Generic.List[string]'
    $foundProc = $false
    foreach ($part in ($currentProcessPath -split ';')) {
        if ([string]::IsNullOrWhiteSpace($part)) {
            continue
        }
        $normalizedPart = $part.Trim().TrimEnd('\')
        if ([string]::Equals($normalizedPart, $normalizedTargetProc, [System.StringComparison]::OrdinalIgnoreCase)) {
            if ($Add -and -not $foundProc) {
                $procSegments.Add($part)
                $foundProc = $true
            }
            continue
        }
        $procSegments.Add($part)
    }
    if ($Add -and -not $foundProc) {
        $procSegments.Add($Dir)
    }
    $env:PATH = $procSegments.ToArray() -join ';'

    if ($changedRegistry) {
        [UIntPtr]$broadcastResult = [UIntPtr]::Zero
        [void][SwirlWallpaper.NativeMethods]::SendMessageTimeoutW(
            [SwirlWallpaper.NativeMethods]::HWND_BROADCAST,
            [SwirlWallpaper.NativeMethods]::WM_SETTINGCHANGE,
            [UIntPtr]::Zero,
            'Environment',
            [SwirlWallpaper.NativeMethods]::SMTO_ABORTIFHUNG,
            2000,
            [ref]$broadcastResult
        )
    }
}

function Resolve-AndDownloadRelease {
    param(
        [string]$BaseUrl,
        [string]$RequestedVersion,
        [string]$TempDir
    )
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    Assert-SwirlValidVersionTag -Tag $RequestedVersion

    $cleanBase = $BaseUrl.TrimEnd('/')
    if ([string]::IsNullOrEmpty($cleanBase)) {
        throw 'Release base URL cannot be empty.'
    }

    if (-not [string]::IsNullOrEmpty($RequestedVersion)) {
        $sumsUrl = "$cleanBase/releases/download/$RequestedVersion/SHA256SUMS.txt"
    } else {
        $sumsUrl = "$cleanBase/releases/latest/download/SHA256SUMS.txt"
    }

    $sumsPath = Join-Path $TempDir 'SHA256SUMS.txt'
    Write-Host "Fetching checksums from $sumsUrl..."
    Invoke-WebRequest -Uri $sumsUrl -OutFile $sumsPath -UseBasicParsing

    $expectedSha = ''
    $assetName = ''
    $resolvedTag = ''
    $pattern = '^([0-9a-fA-F]{64})\s+\*?(swirl-wallpaper-([A-Za-z0-9._-]+)-windows-x86_64\.exe)$'
    $lines = [System.IO.File]::ReadAllText($sumsPath) -split '\r?\n'
    foreach ($line in $lines) {
        if ($line -match $pattern) {
            $candSha = $Matches[1]
            $candAsset = $Matches[2]
            $candTag = $Matches[3]
            if ($candTag -eq '.' -or $candTag.Contains('..')) {
                continue
            }
            if (-not [string]::IsNullOrEmpty($RequestedVersion) -and $candTag -cne $RequestedVersion) {
                continue
            }
            $expectedSha = $candSha.ToLowerInvariant()
            $assetName = $candAsset
            $resolvedTag = $candTag
            break
        }
    }

    if ([string]::IsNullOrEmpty($expectedSha) -or [string]::IsNullOrEmpty($assetName) -or [string]::IsNullOrEmpty($resolvedTag)) {
        if (-not [string]::IsNullOrEmpty($RequestedVersion)) {
            throw "Could not find SHA-256 entry for swirl-wallpaper-$RequestedVersion-windows-x86_64.exe in SHA256SUMS.txt."
        }
        throw 'Could not find SHA-256 entry for windows-x86_64.exe in SHA256SUMS.txt.'
    }

    $assetUrl = "$cleanBase/releases/download/$resolvedTag/$assetName"
    $downloadedExe = Join-Path $TempDir $assetName
    Write-Host "Downloading $assetName..."
    Invoke-WebRequest -Uri $assetUrl -OutFile $downloadedExe -UseBasicParsing

    $actualSha = (Get-FileHash -LiteralPath $downloadedExe -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualSha -cne $expectedSha) {
        throw "SHA-256 checksum mismatch for $assetName (expected $expectedSha, got $actualSha)."
    }

    return @{
        ExePath = $downloadedExe
        Tag = $resolvedTag
    }
}

function Get-SwirlUninstallScriptContent {
    param(
        [string]$InstallDirPath,
        [string]$ShortcutPath
    )
    $escapedInstallDir = $InstallDirPath -replace "'", "''"
    $escapedShortcutPath = $ShortcutPath -replace "'", "''"

    $header = @"
param(
    [switch]`$Purge
)

Set-StrictMode -Version Latest
`$ErrorActionPreference = 'Stop'

`$InstallDir = '$escapedInstallDir'
`$ShortcutPath = '$escapedShortcutPath'
"@

    $nativeBlock = "if (-not ('SwirlWallpaper.NativeMethods' -as [type])) {`r`n    Add-Type -TypeDefinition @'`r`n" + (Get-SwirlNativeMethodsSource) + "`r`n'@`r`n}`r`n"

    $body = @'
$ExePath = Join-Path $InstallDir 'swirl-wallpaper.exe'
$ControlWindowClass = 'SwirlWallpaperControlClass'
$RunRegSubKey = 'Software\Microsoft\Windows\CurrentVersion\Run'
$RunValueName = 'SwirlWallpaper'
$UninstallRegPath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper'

__NATIVE_METHODS_BLOCK__

$fullTargetPath = [System.IO.Path]::GetFullPath($ExePath)
$trackedPids = New-Object 'System.Collections.Generic.HashSet[int]'

$hwnd = [SwirlWallpaper.NativeMethods]::FindWindowW($ControlWindowClass, $null)
if ($hwnd -ne [IntPtr]::Zero) {
    [uint32]$windowPid = 0
    [void][SwirlWallpaper.NativeMethods]::GetWindowThreadProcessId($hwnd, [ref]$windowPid)
    if ($windowPid -gt 0) {
        [void]$trackedPids.Add([int]$windowPid)
    }
    [void][SwirlWallpaper.NativeMethods]::PostMessageW(
        $hwnd,
        [SwirlWallpaper.NativeMethods]::WM_CLOSE,
        [IntPtr]::Zero,
        [IntPtr]::Zero
    )
}

$namedProcs = @(Get-Process -Name 'swirl-wallpaper' -ErrorAction SilentlyContinue)
foreach ($proc in $namedProcs) {
    $fullProcPath = $null
    try {
        if (-not [string]::IsNullOrEmpty($proc.Path)) {
            $fullProcPath = [System.IO.Path]::GetFullPath($proc.Path)
        }
    } catch {
        $fullProcPath = $null
    }
    if (-not [string]::IsNullOrEmpty($fullProcPath) -and [string]::Equals($fullProcPath, $fullTargetPath, [System.StringComparison]::OrdinalIgnoreCase)) {
        [void]$trackedPids.Add($proc.Id)
    }
}

if ($trackedPids.Count -gt 0) {
    $deadline = [DateTime]::UtcNow.AddMilliseconds(3000)
    while ([DateTime]::UtcNow -lt $deadline) {
        $aliveCount = 0
        foreach ($procId in $trackedPids) {
            if ($null -ne (Get-Process -Id $procId -ErrorAction SilentlyContinue)) {
                $aliveCount++
            }
        }
        if ($aliveCount -eq 0) {
            break
        }
        Start-Sleep -Milliseconds 100
    }

    $forceStopped = $false
    foreach ($procId in $trackedPids) {
        if ($null -ne (Get-Process -Id $procId -ErrorAction SilentlyContinue)) {
            try {
                Stop-Process -Id $procId -Force -ErrorAction Stop
                $forceStopped = $true
            } catch {
                # Process may have exited between check and Stop-Process.
            }
        }
    }
    if ($forceStopped) {
        $killDeadline = [DateTime]::UtcNow.AddMilliseconds(1000)
        while ([DateTime]::UtcNow -lt $killDeadline) {
            $remaining = 0
            foreach ($procId in $trackedPids) {
                if ($null -ne (Get-Process -Id $procId -ErrorAction SilentlyContinue)) {
                    $remaining++
                }
            }
            if ($remaining -eq 0) {
                break
            }
            Start-Sleep -Milliseconds 50
        }
    }
}

$runKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($RunRegSubKey, $true)
if ($null -ne $runKey) {
    try {
        if (@($runKey.GetValueNames()) -contains $RunValueName) {
            $runKey.DeleteValue($RunValueName, $false)
        }
    } finally {
        $runKey.Close()
    }
}

if (Test-Path -LiteralPath $UninstallRegPath) {
    Remove-Item -LiteralPath $UninstallRegPath -Recurse -Force
}

if (Test-Path -LiteralPath $ShortcutPath) {
    Remove-Item -LiteralPath $ShortcutPath -Force
}

$envKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
$changedPath = $false
if ($null -ne $envKey) {
    try {
        $valueNames = @($envKey.GetValueNames())
        if ($valueNames -contains 'Path') {
            $rawPath = [string]$envKey.GetValue(
                'Path',
                '',
                [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames
            )
            $valueKind = [Microsoft.Win32.RegistryValueKind]::ExpandString
            $existingKind = $envKey.GetValueKind('Path')
            if ($existingKind -eq [Microsoft.Win32.RegistryValueKind]::String -and $rawPath -notmatch '%') {
                $valueKind = [Microsoft.Win32.RegistryValueKind]::String
            }

            $normalizedTarget = $InstallDir.Trim().TrimEnd('\')
            $segments = New-Object 'System.Collections.Generic.List[string]'
            foreach ($part in ($rawPath -split ';')) {
                if ([string]::IsNullOrWhiteSpace($part)) {
                    continue
                }
                $normalizedPart = $part.Trim().TrimEnd('\')
                if ([string]::Equals($normalizedPart, $normalizedTarget, [System.StringComparison]::OrdinalIgnoreCase)) {
                    continue
                }
                $segments.Add($part)
            }

            $newRawPath = $segments.ToArray() -join ';'
            if ($newRawPath -cne $rawPath) {
                $envKey.SetValue('Path', $newRawPath, $valueKind)
                $changedPath = $true
            }
        }
    } finally {
        $envKey.Close()
    }
}

$normalizedTargetProc = $InstallDir.Trim().TrimEnd('\')
$procSegments = New-Object 'System.Collections.Generic.List[string]'
foreach ($part in ([string]$env:PATH -split ';')) {
    if ([string]::IsNullOrWhiteSpace($part)) {
        continue
    }
    $normalizedPart = $part.Trim().TrimEnd('\')
    if ([string]::Equals($normalizedPart, $normalizedTargetProc, [System.StringComparison]::OrdinalIgnoreCase)) {
        continue
    }
    $procSegments.Add($part)
}
$env:PATH = $procSegments.ToArray() -join ';'

if ($changedPath) {
    [UIntPtr]$broadcastResult = [UIntPtr]::Zero
    [void][SwirlWallpaper.NativeMethods]::SendMessageTimeoutW(
        [SwirlWallpaper.NativeMethods]::HWND_BROADCAST,
        [SwirlWallpaper.NativeMethods]::WM_SETTINGCHANGE,
        [UIntPtr]::Zero,
        'Environment',
        [SwirlWallpaper.NativeMethods]::SMTO_ABORTIFHUNG,
        2000,
        [ref]$broadcastResult
    )
}

if (-not [string]::IsNullOrWhiteSpace($env:TEMP) -and (Test-Path -LiteralPath $env:TEMP)) {
    Set-Location -LiteralPath $env:TEMP
}

if (Test-Path -LiteralPath $InstallDir) {
    $removed = $false
    for ($attempt = 1; $attempt -le 5; $attempt++) {
        try {
            Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction Stop
            $removed = $true
            break
        } catch {
            if ($attempt -eq 5) {
                throw
            }
            Start-Sleep -Milliseconds 200
        }
    }
    if ($removed) {
        Write-Host "Removed install directory: $InstallDir"
    }
}

$configPath = Join-Path $env:APPDATA 'swirl-wallpaper\config.toml'
if ($Purge) {
    if (Test-Path -LiteralPath $configPath) {
        Remove-Item -LiteralPath $configPath -Force
        Write-Host "Removed user config: $configPath"
    }
    $configDir = Split-Path -Path $configPath -Parent
    if (Test-Path -LiteralPath $configDir) {
        $remaining = @(Get-ChildItem -LiteralPath $configDir -Force -ErrorAction SilentlyContinue)
        if ($remaining.Count -eq 0) {
            Remove-Item -LiteralPath $configDir -Force -ErrorAction SilentlyContinue
        }
    }
} elseif (Test-Path -LiteralPath $configPath) {
    Write-Host "Preserved user config: $configPath (pass -Purge to remove)"
}

Write-Host 'swirl-wallpaper has been uninstalled.'
'@

    $renderedBody = $body.Replace('__NATIVE_METHODS_BLOCK__', $nativeBlock)
    return ($header + "`r`n" + $renderedBody)
}

function Write-UninstallScript {
    param(
        [string]$InstallDirPath,
        [string]$ShortcutPath
    )
    $scriptPath = Join-Path $InstallDirPath 'uninstall.ps1'
    $content = Get-SwirlUninstallScriptContent -InstallDirPath $InstallDirPath -ShortcutPath $ShortcutPath
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($scriptPath, $content, $utf8NoBom)
    return $scriptPath
}

function Invoke-SwirlUninstall {
    param(
        [string]$InstallDirPath,
        [string]$ShortcutPath,
        [switch]$PurgeConfig
    )
    $content = Get-SwirlUninstallScriptContent -InstallDirPath $InstallDirPath -ShortcutPath $ShortcutPath
    $scriptBlock = [scriptblock]::Create($content)
    & $scriptBlock -Purge:$PurgeConfig
}

# --- Main ---

if ([string]::IsNullOrWhiteSpace($InstallDir)) {
    if ([string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        throw 'LOCALAPPDATA is not set; pass -InstallDir explicitly.'
    }
    $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\swirl-wallpaper'
}
$resolvedInstallDir = Resolve-SwirlFullPath -PathValue $InstallDir

if ([string]::IsNullOrWhiteSpace($env:APPDATA)) {
    throw 'APPDATA is not set; cannot resolve Start Menu and config paths.'
}
$shortcutPath = Join-Path $env:APPDATA (Join-Path 'Microsoft\Windows\Start Menu\Programs' $ShortcutFileName)

Assert-SwirlValidVersionTag -Tag $Version

if ($Uninstall) {
    Invoke-SwirlUninstall -InstallDirPath $resolvedInstallDir -ShortcutPath $shortcutPath -PurgeConfig:$Purge
    return
}

if (-not [Environment]::Is64BitOperatingSystem) {
    throw 'swirl-wallpaper requires a 64-bit Windows operating system (x86_64).'
}

$exeDest = Join-Path $resolvedInstallDir 'swirl-wallpaper.exe'
$tempDir = $null
$resolvedTag = ''

try {
    $exeSrc = ''
    if (-not [string]::IsNullOrWhiteSpace($BinaryPath)) {
        if (-not (Test-Path -LiteralPath $BinaryPath -PathType Leaf)) {
            throw "Local binary not found: $BinaryPath"
        }
        $exeSrc = (Resolve-Path -LiteralPath $BinaryPath).ProviderPath
        $resolvedTag = if (-not [string]::IsNullOrEmpty($Version)) { $Version } else { 'local' }
    } else {
        $baseUrl = [Environment]::GetEnvironmentVariable('SWIRL_RELEASE_BASE_URL')
        if ([string]::IsNullOrWhiteSpace($baseUrl)) {
            $baseUrl = $DefaultReleaseBaseUrl
        }
        $tempDir = Join-Path $env:TEMP ('swirl-wallpaper-install-' + [Guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $tempDir -Force | Out-Null
        $release = Resolve-AndDownloadRelease -BaseUrl $baseUrl -RequestedVersion $Version -TempDir $tempDir
        $exeSrc = $release.ExePath
        $resolvedTag = $release.Tag
    }

    Stop-SwirlWallpaperDaemon -TargetExePath $exeDest

    New-Item -ItemType Directory -Path $resolvedInstallDir -Force | Out-Null
    Copy-Item -LiteralPath $exeSrc -Destination $exeDest -Force
} finally {
    if ($null -ne $tempDir -and (Test-Path -LiteralPath $tempDir)) {
        Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

$uninstallScript = Write-UninstallScript -InstallDirPath $resolvedInstallDir -ShortcutPath $shortcutPath

if (-not $NoPath) {
    Update-UserPath -Dir $resolvedInstallDir -Add $true
}

if (-not $NoShortcut) {
    $shortcutDir = Split-Path -Path $shortcutPath -Parent
    if (-not (Test-Path -LiteralPath $shortcutDir)) {
        New-Item -ItemType Directory -Path $shortcutDir -Force | Out-Null
    }
    $shell = New-Object -ComObject WScript.Shell
    try {
        $shortcut = $shell.CreateShortcut($shortcutPath)
        $shortcut.TargetPath = $exeDest
        $shortcut.WorkingDirectory = $resolvedInstallDir
        $shortcut.Description = 'KNPiMI Swirl Animated Wallpaper'
        $shortcut.Save()
    } finally {
        [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($shell)
    }
}

if (-not $NoUninstallEntry) {
    $displayVersion = $resolvedTag -replace '^v', ''
    $exeInfo = Get-Item -LiteralPath $exeDest
    $estimatedSizeKb = [int][Math]::Max(1, [Math]::Ceiling($exeInfo.Length / 1KB))
    $uninstallCmd = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstallScript`""

    New-Item -Path $UninstallRegPath -Force | Out-Null
    New-ItemProperty -LiteralPath $UninstallRegPath -Name 'DisplayName' -Value 'Swirl Wallpaper' -PropertyType String -Force | Out-Null
    New-ItemProperty -LiteralPath $UninstallRegPath -Name 'DisplayVersion' -Value $displayVersion -PropertyType String -Force | Out-Null
    New-ItemProperty -LiteralPath $UninstallRegPath -Name 'Publisher' -Value 'KNPiMI' -PropertyType String -Force | Out-Null
    New-ItemProperty -LiteralPath $UninstallRegPath -Name 'InstallLocation' -Value $resolvedInstallDir -PropertyType String -Force | Out-Null
    New-ItemProperty -LiteralPath $UninstallRegPath -Name 'DisplayIcon' -Value $exeDest -PropertyType String -Force | Out-Null
    New-ItemProperty -LiteralPath $UninstallRegPath -Name 'UninstallString' -Value $uninstallCmd -PropertyType String -Force | Out-Null
    New-ItemProperty -LiteralPath $UninstallRegPath -Name 'NoModify' -Value 1 -PropertyType DWord -Force | Out-Null
    New-ItemProperty -LiteralPath $UninstallRegPath -Name 'NoRepair' -Value 1 -PropertyType DWord -Force | Out-Null
    New-ItemProperty -LiteralPath $UninstallRegPath -Name 'EstimatedSize' -Value $estimatedSizeKb -PropertyType DWord -Force | Out-Null
}

if (-not $NoAutostart) {
    if (-not (Test-Path -LiteralPath $RunRegPath)) {
        New-Item -Path $RunRegPath -Force | Out-Null
    }
    New-ItemProperty -LiteralPath $RunRegPath -Name $RunValueName -Value ('"' + $exeDest + '"') -PropertyType String -Force | Out-Null
}

if (-not $NoStart) {
    Start-Process -FilePath $exeDest -WorkingDirectory $resolvedInstallDir
}

Write-Host ''
Write-Host "Installed swirl-wallpaper ($resolvedTag) to: $resolvedInstallDir"
Write-Host "Binary: $exeDest"
if (-not $NoStart) {
    Write-Host 'Daemon started. Use the system tray icon to open settings or quit.'
}
Write-Host 'Commands:'
Write-Host '  swirl-wallpaper settings'
Write-Host '  swirl-wallpaper set --preset cybersec --lang en'
Write-Host '  swirl-wallpaper show'
Write-Host "Uninstall: powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstallScript`""
