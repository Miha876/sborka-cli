$ErrorActionPreference = "Stop"

try {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
} catch {
    # Ignore on platforms where SecurityProtocol is managed automatically
}

$Repo = "Miha876/sborka-cli"
$ApiUrl = "https://api.github.com/repos/$Repo/releases/latest"
$InstallDir = Join-Path $env:LOCALAPPDATA "sborka\bin"
$TargetExe = Join-Path $InstallDir "sborka.exe"
$Headers = @{
    "User-Agent" = "sborka-cli"
    "Accept"     = "application/vnd.github+json"
}

Write-Host "Fetching latest release for $Repo..." -ForegroundColor Cyan
$Release = Invoke-RestMethod -Uri $ApiUrl -Headers $Headers
$Asset = $Release.assets | Where-Object { $_.name -like "sborka-cli_*_x64-windows.zip" } | Select-Object -First 1

if (-not $Asset) {
    throw "Could not find Windows x64 archive (sborka-cli_*_x64-windows.zip) in release $($Release.tag_name)."
}

$TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("sborka-install-" + [System.Guid]::NewGuid().ToString("N"))
$ZipPath = Join-Path $TempDir $Asset.name
$ExtractDir = Join-Path $TempDir "extract"

try {
    New-Item -ItemType Directory -Path $TempDir -Force | Out-Null
    New-Item -ItemType Directory -Path $ExtractDir -Force | Out-Null
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null

    Write-Host "Downloading $($Asset.name) ($($Release.tag_name))..." -ForegroundColor Cyan
    Invoke-WebRequest -Uri $Asset.browser_download_url -Headers @{ "User-Agent" = "sborka-cli" } -OutFile $ZipPath -UseBasicParsing

    Expand-Archive -Path $ZipPath -DestinationPath $ExtractDir -Force

    $FoundExe = Get-ChildItem -Path $ExtractDir -Filter "sborka.exe" -Recurse | Select-Object -First 1
    if (-not $FoundExe) {
        throw "sborka.exe was not found inside $($Asset.name)."
    }

    Copy-Item -Path $FoundExe.FullName -Destination $TargetExe -Force

    # Add install directory to User PATH without duplicates and without admin rights
    $NormalizedInstall = $InstallDir.TrimEnd('\')
    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $Entries = @()
    if (-not [string]::IsNullOrWhiteSpace($UserPath)) {
        $Entries = $UserPath -split ';' | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
    }

    $AlreadyInPath = $false
    foreach ($Entry in $Entries) {
        if ($Entry.Trim().TrimEnd('\').Equals($NormalizedInstall, [System.StringComparison]::OrdinalIgnoreCase)) {
            $AlreadyInPath = $true
            break
        }
    }

    if (-not $AlreadyInPath) {
        $NewUserPath = if ($Entries.Count -gt 0) {
            ($Entries + $InstallDir) -join ';'
        } else {
            $InstallDir
        }
        [Environment]::SetEnvironmentVariable("Path", $NewUserPath, "User")
        Write-Host "Added $InstallDir to your User PATH." -ForegroundColor Green
    }

    # Also update PATH in the current session so `sborka` works immediately
    $SessionEntries = ($env:Path -split ';') | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
    $InSession = $false
    foreach ($Entry in $SessionEntries) {
        if ($Entry.Trim().TrimEnd('\').Equals($NormalizedInstall, [System.StringComparison]::OrdinalIgnoreCase)) {
            $InSession = $true
            break
        }
    }
    if (-not $InSession) {
        $env:Path = "$InstallDir;$env:Path"
    }

    $InstalledVersion = & $TargetExe --version
    Write-Host ""
    Write-Host "Installed: $InstalledVersion" -ForegroundColor Green
    Write-Host "Location:  $TargetExe" -ForegroundColor DarkGray
    Write-Host "Restart your terminal so 'sborka' is available in all new sessions." -ForegroundColor Yellow
} finally {
    if (Test-Path $TempDir) {
        Remove-Item -Path $TempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
