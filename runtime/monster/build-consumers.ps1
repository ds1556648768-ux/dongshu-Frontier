param([string[]]$Only)
$ErrorActionPreference='Stop'
Push-Location
try {
$root=Split-Path -Parent $PSScriptRoot
. "$root\toolchain\Use-GU.ps1"
$env:Path="$(Split-Path -Parent (Get-Command gcc.exe).Source);$env:Path"
$project=Join-Path $root 'frontier-monster-runtime'
$flags=@()
if($Only){$flags=@('--only')+$Only}
python -B -X utf8 "$project\variants.py" @flags
if($LASTEXITCODE){throw 'variant build failed'}
} finally { Pop-Location }
