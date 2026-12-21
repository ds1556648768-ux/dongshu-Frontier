$ErrorActionPreference='Stop'
Push-Location
try {
$root=Split-Path -Parent $PSScriptRoot
. "$root\toolchain\Use-GU.ps1"
$env:Path="$(Split-Path -Parent (Get-Command gcc.exe).Source);$env:Path"
$project=Join-Path $root 'frontier-monster-runtime'
$env:CARGO_TARGET_DIR=Join-Path $project 'target'
$packer=Join-Path $root 'toolchain\pack\target\release\gu-pack.exe'
Set-Location $project
foreach($crate in 'frontier_contact_runtime','frontier_combat_runtime'){
 $flags=@()
 if($crate -eq 'frontier_combat_runtime'){$flags=@('--manifest-path',"$project\combat\Cargo.toml")}
 cargo -Zjson-target-spec build --offline --locked --release --quiet @flags
 if($LASTEXITCODE){throw "build $crate"}
 & $packer "$env:CARGO_TARGET_DIR\armv7a-none-eabi\release\lib$crate.so" "$project\$crate.nro"
 if($LASTEXITCODE){throw "pack $crate"}
 Get-FileHash "$project\$crate.nro" |Select-Object Hash
}
& "$project\build-consumers.ps1"
} finally { Pop-Location }
