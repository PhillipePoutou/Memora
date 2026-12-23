# Installation puis mise à niveau. Usage : essai.ps1 ANCIEN.exe NOUVEAU.exe VERSION
param([string]$Ancien, [string]$Nouveau, [string]$Version)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
# Remplace l'application installée et crée des données : machines jetables seulement.
if (-not $env:CI) { throw 'Réservé à la CI.' }
$folder = "$env:LOCALAPPDATA\Programs\Memora"
$exe = "$folder\Memora.exe"
$entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{FFEE6B0F-CB56-48AE-BF43-7E4DBE8197C7}_is1'
$silent = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'

function Invoke-Waiting([string]$program) {
    $process = Start-Process -FilePath $program -ArgumentList $silent -Wait -PassThru
    if ($process.ExitCode) { throw "$program a rendu $($process.ExitCode)" }
}

Invoke-Waiting (Resolve-Path $Ancien)
python packaging/base.py creer
Invoke-Waiting (Resolve-Path $Nouveau)

if ((Get-ItemProperty $entry).DisplayVersion -ne $Version) { throw 'Version enregistrée inattendue.' }
foreach ($file in $exe, "$folder\LICENCES.txt",
        "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Memora.lnk") {
    if (-not (Test-Path $file)) { throw "Absent : $file" }
}
$programs = (New-Object -ComObject Shell.Application).Namespace(
    "$env:APPDATA\Microsoft\Windows\Start Menu\Programs")
$id = $programs.ParseName('Memora.lnk').ExtendedProperty('System.AppUserModel.ID')
if ($id -ne 'io.github.phillipepoutou.memora') { throw "Identifiant du raccourci : « $id »" }
# L'exécutable est une application graphique : sa sortie se lit par un tube.
$said = (& $exe --version | Out-String).Trim()
if ($said -ne "Memora $Version") { throw "--version rend « $said »" }
if ((Get-Item $exe).VersionInfo.ProductVersion -ne $Version) { throw 'Version des propriétés inattendue.' }
if (-not (Select-String -Path "$folder\LICENCES.txt" -SimpleMatch 'Composants tiers' -Quiet)) {
    throw 'Licences vides ou tronquées.'
}
python packaging/base.py intacte
python packaging/base.py demarrer $exe

Invoke-Waiting "$folder\unins000.exe"
# Le désinstallateur se poursuit dans une copie de lui-même.
for ($i = 0; (Test-Path $exe) -and $i -lt 60; $i++) { Start-Sleep 1 }
if (Test-Path $exe) { throw 'La désinstallation a laissé Memora.exe.' }
python packaging/base.py migree
