param([string]$Consumer="$PSScriptRoot\..\mi-ru\plugin")
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    $env:CARGO_TARGET_DIR="$PSScriptRoot\target"
    if(!$env:WORKSHOP_CALLER){$env:WORKSHOP_CALLER='Codex'}
    $monitor='F:/MHF cn/equipment_workshop/tool_activity.py'
    python -B -X utf8 $monitor --caller $env:WORKSHOP_CALLER --task 'GU hunter clock' -- python -B -X utf8 prepare.py
    if($LASTEXITCODE){throw 'prepare'}
    python -B -X utf8 $monitor --caller $env:WORKSHOP_CALLER --task 'GU crystal clock' -- python -B -X utf8 prepare_clock.py $Consumer
    if($LASTEXITCODE){throw 'consumer'}
    $out="$PSScriptRoot\dist\clock"
    New-Item -ItemType Directory -Force -Path $out |Out-Null
    foreach($name in 'frontier_hunter_runtime','mi_ru'){
        $features=@()
        $folder='runtime'
        if($name -eq 'mi_ru'){$folder='clock-host/plugin';$features=@('--features','crystal-fhr')}
        Push-Location $folder
        try {
            cargo -Zjson-target-spec build --quiet --offline --locked --release @features
            if($LASTEXITCODE){throw $name}
            & 'F:\GU\toolchain\pack\target\release\gu-pack.exe' "$env:CARGO_TARGET_DIR\armv7a-none-eabi\release\lib$name.so" "$out\$name.nro"
            if($LASTEXITCODE){throw 'pack'}
        } finally {Pop-Location}
    }
    python -B -X utf8 clock_readback.py
    if($LASTEXITCODE){throw 'readback'}
} finally {Pop-Location}