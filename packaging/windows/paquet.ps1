# Produit l'installateur depuis target\paquets. Usage : paquet.ps1 VERSION DOSSIER
param([string]$Version, [string]$Sortie)
$ErrorActionPreference = 'Stop'
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
New-Item -ItemType Directory -Force $Sortie | Out-Null
$out = (Resolve-Path $Sortie).Path
& $iscc /Qp "/DVersion=$Version" "/DSource=$root\target\paquets" "/DSortie=$out" `
    "$PSScriptRoot\memora.iss"
if ($LASTEXITCODE) { throw 'Inno Setup a échoué.' }
