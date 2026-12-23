# Signe les fichiers donnés si WINDOWS_CERT_PFX (base64) est défini, sinon ne fait rien.
$ErrorActionPreference = 'Stop'
if (-not $env:WINDOWS_CERT_PFX) {
    Write-Host 'Pas de certificat : fichiers non signés.'
    return
}
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" |
    Sort-Object FullName | Select-Object -Last 1
$pfx = Join-Path $env:RUNNER_TEMP 'certificat.pfx'
try {
    [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERT_PFX))
    foreach ($file in $args) {
        & $signtool.FullName sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 `
            /f $pfx /p $env:WINDOWS_CERT_PASSWORD $file
        if ($LASTEXITCODE) { throw "Signature impossible : $file" }
    }
} finally {
    Remove-Item $pfx -ErrorAction SilentlyContinue
}
