# Check owned workspace source files, excluding generated build output.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$limit = 800
$extensions = @('.rs', '.wgsl', '.toml', '.ps1')
$excluded = @('target', '.git', '.agents', '.codex', '.aws')

function Get-WorkspaceSource([string]$directory) {
    foreach ($item in Get-ChildItem -LiteralPath $directory -Force) {
        if ($item.PSIsContainer) {
            if ($item.Name -notin $excluded -and -not ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                Get-WorkspaceSource $item.FullName
            }
        } elseif ($item.Extension -in $extensions) {
            $item
        }
    }
}

$files = @(Get-WorkspaceSource $root)
$violations = @()
foreach ($file in $files) {
    $lines = [IO.File]::ReadAllLines($file.FullName).Length
    if ($lines -gt $limit) {
        $relative = $file.FullName.Substring($root.Length + 1)
        $violations += "$relative ($lines lines)"
    }
}

if ($violations.Count -gt 0) {
    $violations | ForEach-Object { Write-Host $_ -ForegroundColor Red }
    exit 1
}

Write-Host "Line limit passed: $($files.Count) source files, maximum $limit lines each."
