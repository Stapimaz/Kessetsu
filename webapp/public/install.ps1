param([string]$Version = 'latest', [string]$InstallDir = '', [switch]$NoPath)

# Kessetsu per-user installer. Source: github.com/Stapimaz/Kessetsu.
# No elevation, execution-policy changes, telemetry, or simulator downloads.
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

function Get-KessetsuPlatform([string]$System = $env:OS, [string]$Architecture = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()) {
    if ($System -ne 'Windows_NT') { throw 'Use https://kessetsu.com/install.sh on macOS or Linux.' }
    if ($Architecture -ne 'X64') {
        throw 'Windows installation currently supports x86-64 only. Use the Web Hub on other architectures.'
    }
    return 'windows-x86_64'
}

function Get-KessetsuRelease([string]$RequestedVersion) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    if ($RequestedVersion -eq 'latest') {
        $url = 'https://github.com/Stapimaz/Kessetsu/releases/latest'
        $location = $null
        $maxAttempts = 3
        for ($attempt = 1; $attempt -le $maxAttempts; $attempt++) {
            try {
                $request = [System.Net.HttpWebRequest]::Create($url)
                $request.AllowAutoRedirect = $false
                $request.Method = 'HEAD'
                $request.UserAgent = 'Kessetsu-Installer'
                $request.Timeout = 60000
                $response = $request.GetResponse()
                try {
                    $location = $response.Headers['Location']
                } finally {
                    $response.Dispose()
                }
                break
            } catch [System.Net.WebException] {
                if ($_.Exception.Response -and $_.Exception.Response.Headers['Location']) {
                    $location = $_.Exception.Response.Headers['Location']
                    $_.Exception.Response.Dispose()
                    break
                }
                if ($attempt -ge $maxAttempts) { throw }
                Start-Sleep -Seconds 2
            } catch {
                if ($attempt -ge $maxAttempts) { throw }
                Start-Sleep -Seconds 2
            }
        }
        if (-not $location -or $location -notmatch '^(?:https://github\.com)?/Stapimaz/Kessetsu/releases/tag/(v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*))$') {
            throw 'Unexpected release redirect while resolving the latest Kessetsu release.'
        }
        return [pscustomobject]@{ tag_name = $Matches[1]; draft = $false; prerelease = $false }
    } elseif ($RequestedVersion -match '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$') {
        return [pscustomobject]@{ tag_name = 'v' + $RequestedVersion; draft = $false; prerelease = $false }
    } else {
        throw 'Version must be latest or a stable version such as 1.0.0.'
    }
}

function Receive-KessetsuFile([string]$Url, [string]$Destination) {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $maxAttempts = 3
    for ($attempt = 1; $attempt -le $maxAttempts; $attempt++) {
        try {
            Invoke-WebRequest -Uri $Url -OutFile $Destination -UseBasicParsing -TimeoutSec 180
            return
        } catch {
            if ($attempt -ge $maxAttempts) { throw }
            Start-Sleep -Seconds 2
        }
    }
}

function Merge-KessetsuPath([string]$ExistingPath, [string]$BinDir) {
    $entries = @($ExistingPath -split ';' | Where-Object { $_ })
    if ($entries -notcontains $BinDir) { $entries += $BinDir }
    return $entries -join ';'
}

function Set-KessetsuPath([string]$BinDir) {
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $updated = Merge-KessetsuPath $userPath $BinDir
    if ($updated -cne $userPath) { [Environment]::SetEnvironmentVariable('Path', $updated, 'User') }
    if (@($env:Path -split ';') -notcontains $BinDir) { $env:Path += ';' + $BinDir }
}

function Install-Kessetsu([string]$RequestedVersion = 'latest', [string]$Root = '', [switch]$SkipPath) {
    $ErrorActionPreference = 'Stop'
    $platform = Get-KessetsuPlatform
    if (-not $Root) {
        if (-not $env:LOCALAPPDATA) { throw 'LOCALAPPDATA is unavailable. Specify -InstallDir explicitly.' }
        $Root = Join-Path $env:LOCALAPPDATA 'Kessetsu'
    }
    $Root = [IO.Path]::GetFullPath($Root).TrimEnd('\', '/')
    foreach ($broadPath in @([IO.Path]::GetPathRoot($Root), $env:USERPROFILE, $env:LOCALAPPDATA)) {
        if ($broadPath -and $Root -eq $broadPath.TrimEnd('\', '/')) { throw 'Choose a dedicated Kessetsu install directory.' }
    }
    $marker = Join-Path $Root '.kessetsu-install'
    if (Test-Path -LiteralPath $Root) {
        if ((Get-Item -LiteralPath $Root).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Install directory must not be a link.' }
        if (-not (Test-Path -LiteralPath $marker) -or (Get-Content -LiteralPath $marker -Raw).Trim() -ne 'kessetsu.install.v1') {
            throw "Refusing to overwrite an unmanaged directory: $Root. Choose another -InstallDir."
        }
    } else {
        New-Item -ItemType Directory -Path $Root | Out-Null
        Set-Content -LiteralPath $marker -Value 'kessetsu.install.v1' -Encoding ascii
    }
    $lock = $null
    $scratch = $null
    $localBackupDir = $null
    try {
        $lock = [IO.File]::Open((Join-Path $Root '.install-lock'), 'OpenOrCreate', 'ReadWrite', 'None')
        Write-Host 'Finding the official Kessetsu release...'
        $release = Get-KessetsuRelease $RequestedVersion
        if ($release.draft -or $release.prerelease -or $release.tag_name -notmatch '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$') {
            throw 'The release is not a published stable version.'
        }
        $resolvedVersion = $release.tag_name.Substring(1)
        if ($RequestedVersion -ne 'latest' -and $resolvedVersion -ne $RequestedVersion) { throw 'Release version mismatch.' }
        $bundle = "kessetsu-v$resolvedVersion-$platform"
        $archiveName = "$bundle.zip"
        $scratch = Join-Path ([IO.Path]::GetTempPath()) ('kessetsu-install-' + [Guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $scratch | Out-Null
        foreach ($name in @($archiveName, "$archiveName.sha256")) {
            $expectedUrl = "https://github.com/Stapimaz/Kessetsu/releases/download/v$resolvedVersion/$name"
            Receive-KessetsuFile $expectedUrl (Join-Path $scratch $name)
        }
        $archive = Join-Path $scratch $archiveName
        $checksum = (Get-Content -LiteralPath "$archive.sha256" -Raw).Trim()
        if ($checksum -notmatch ('^([a-fA-F0-9]{64})\s+' + [regex]::Escape($archiveName) + '$')) { throw 'Invalid archive checksum record.' }
        $expectedHash = $Matches[1]
        if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expectedHash) { throw 'Archive checksum mismatch; previous installation was not changed.' }
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [IO.Compression.ZipFile]::OpenRead($archive)
        try {
            foreach ($entry in $zip.Entries) {
                if (-not $entry.FullName.StartsWith($bundle + '/', [StringComparison]::Ordinal) -or
                    $entry.FullName -match '(^|/)\.\.(/|$)|\\|:') { throw 'Unsafe archive path.' }
            }
        } finally { $zip.Dispose() }
        Expand-Archive -LiteralPath $archive -DestinationPath (Join-Path $scratch 'unpacked')
        $stage = Join-Path $scratch "unpacked/$bundle"
        $manifest = Get-Content -LiteralPath (Join-Path $stage 'release-manifest.json') -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($manifest.schema_version -ne 'kessetsu.release.v1' -or $manifest.version -ne $resolvedVersion -or
            $manifest.target -ne $platform -or $manifest.executable -ne 'kess.exe' -or $manifest.simulator.policy -notmatch '^bundled-ngspice-\d+$') {
            throw 'Release manifest does not match the requested platform/version.'
        }
        $binary = Join-Path $stage 'kess.exe'
        if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant() -cne $manifest.executable_sha256.ToLowerInvariant()) { throw 'Executable checksum mismatch.' }
        if (-not (Test-Path -LiteralPath (Join-Path $stage 'tools/ngspice/bin/ngspice_con.exe'))) { throw 'Bundled simulator is missing.' }
        $probe = (& $binary --version | Out-String).Trim()
        if ($LASTEXITCODE -ne 0 -or $probe -cne "kess $resolvedVersion") { throw 'Installed CLI could not be verified.' }
        $releases = Join-Path $Root 'releases'
        $bin = Join-Path $Root 'bin'
        foreach ($dir in @($releases, $bin)) {
            if (Test-Path -LiteralPath $dir) {
                if ((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Managed directories must not be links.' }
            } else { New-Item -ItemType Directory -Path $dir | Out-Null }
        }
        $installId = "v$resolvedVersion-" + [Guid]::NewGuid().ToString('N')
        $releaseDir = Join-Path $releases $installId
        Move-Item -LiteralPath $stage -Destination $releaseDir
        # File.Replace requires source, destination, and backup to reside on the same volume.
        # Keep temporary backups out of $bin (which is on PATH) and delete them on success.
        if ([IO.Path]::GetPathRoot($scratch) -ieq [IO.Path]::GetPathRoot($bin)) {
            $backupRoot = $scratch
        } else {
            $localBackupDir = Join-Path $Root ('.install-backup-' + [Guid]::NewGuid().ToString('N'))
            New-Item -ItemType Directory -Path $localBackupDir | Out-Null
            $backupRoot = $localBackupDir
        }
        $binTools = Join-Path $bin 'tools'
        $pendingTools = Join-Path $bin ('tools-' + [Guid]::NewGuid().ToString('N'))
        $exeLauncher = Join-Path $bin 'kess.exe'
        $pendingExe = Join-Path $bin ('kess-' + [Guid]::NewGuid().ToString('N') + '.exe')
        $launcher = Join-Path $bin 'kess.cmd'
        $pending = Join-Path $bin ('kess-' + [Guid]::NewGuid().ToString('N') + '.cmd')
        try {
            Copy-Item -LiteralPath (Join-Path $releaseDir 'tools') -Destination $pendingTools -Recurse -Force
            if (Test-Path -LiteralPath $binTools) { Remove-Item -LiteralPath $binTools -Recurse -Force }
            Move-Item -LiteralPath $pendingTools -Destination $binTools
            Copy-Item -LiteralPath (Join-Path $releaseDir 'kess.exe') -Destination $pendingExe -Force
            if (Test-Path -LiteralPath $exeLauncher) {
                $exeBackup = Join-Path $backupRoot ('previous-' + [Guid]::NewGuid().ToString('N') + '.exe')
                [IO.File]::Replace($pendingExe, $exeLauncher, $exeBackup)
                Remove-Item -LiteralPath $exeBackup -Force -ErrorAction SilentlyContinue
            } else { [IO.File]::Move($pendingExe, $exeLauncher) }
            Set-Content -LiteralPath $pending -Encoding ascii -Value "@echo off`r`n`"%~dp0..\releases\$installId\kess.exe`" %*"
            if (-not $SkipPath) { Set-KessetsuPath $bin }
            if (Test-Path -LiteralPath $launcher) {
                $cmdBackup = Join-Path $backupRoot ('previous-' + [Guid]::NewGuid().ToString('N') + '.cmd')
                [IO.File]::Replace($pending, $launcher, $cmdBackup)
                Remove-Item -LiteralPath $cmdBackup -Force -ErrorAction SilentlyContinue
            } else { [IO.File]::Move($pending, $launcher) }
        } catch {
            foreach ($tempArtifact in @($pendingTools, $pendingExe, $pending)) {
                if (Test-Path -LiteralPath $tempArtifact) {
                    Remove-Item -LiteralPath $tempArtifact -Recurse -Force -ErrorAction SilentlyContinue
                }
            }
            if ($_.Exception -is [IO.IOException] -or $_.Exception -is [UnauthorizedAccessException]) {
                throw "Could not update $exeLauncher because it is currently in use. Close running IDE/agent terminals using kess and retry."
            }
            throw
        }
        Write-Host "Installed Kessetsu $resolvedVersion. Ngspice is included."
        Write-Host "Location: $Root"
        if ($SkipPath) { Write-Host "Run: & '$exeLauncher' --version" }
        else {
            Write-Host 'In this PowerShell session, run: kess --version'
            Write-Host 'If an already-running IDE or AI agent cannot find kess, restart that application to refresh its PATH.'
            Write-Host "Without restarting, use the full command path: & '$exeLauncher' --version"
        }
        Write-Host 'Update: run the same installation command again. Previous bundles are kept for recovery.'
    } finally {
        if ($lock) { $lock.Dispose() }
        if ($localBackupDir -and (Test-Path -LiteralPath $localBackupDir)) {
            Remove-Item -LiteralPath $localBackupDir -Recurse -Force -ErrorAction SilentlyContinue
        }
        if ($scratch) {
            $scratchFull = [IO.Path]::GetFullPath($scratch)
            $tempFull = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
            if ($scratchFull.StartsWith($tempFull, [StringComparison]::OrdinalIgnoreCase) -and
                [IO.Path]::GetFileName($scratchFull) -match '^kessetsu-install-[a-f0-9]{32}$') {
                Remove-Item -LiteralPath $scratchFull -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    }
}

try { Install-Kessetsu -RequestedVersion $Version -Root $InstallDir -SkipPath:$NoPath }
catch { throw "Kessetsu installation failed: $($_.Exception.Message) See https://kessetsu.com/install/ for help." }
