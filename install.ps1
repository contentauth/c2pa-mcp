$ErrorActionPreference = "Stop"

$repo = "contentauth/c2pa-mcp"
$binary = "c2pa-mcp"
$installDir = "$env:USERPROFILE\.local\bin"
$asset = "$binary-x86_64-pc-windows-msvc.exe"

$release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest"
$version = $release.tag_name
$url = "https://github.com/$repo/releases/download/$version/$asset"

Write-Host "Installing $binary $version..."

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Invoke-WebRequest "$url" -OutFile "$installDir\$binary.exe"
Invoke-WebRequest "$url.sha256" -OutFile "$env:TEMP\$binary.sha256"

$expectedHash = (Get-Content "$env:TEMP\$binary.sha256").Split(" ")[0]
$actualHash = (Get-FileHash "$installDir\$binary.exe" -Algorithm SHA256).Hash.ToLower()
Remove-Item "$env:TEMP\$binary.sha256"

if ($actualHash -ne $expectedHash) {
    Remove-Item "$installDir\$binary.exe"
    Write-Error "Checksum verification failed"
    exit 1
}

$path = [Environment]::GetEnvironmentVariable("PATH", "User")
if ($path -notlike "*$installDir*") {
    [Environment]::SetEnvironmentVariable("PATH", "$path;$installDir", "User")
    Write-Host "Added $installDir to PATH (restart your terminal to pick it up)"
}

Write-Host "Installed $binary $version to $installDir\$binary.exe"
