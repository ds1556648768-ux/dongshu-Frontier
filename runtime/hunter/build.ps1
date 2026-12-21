param([switch]$StatusSupport,[switch]$WorldFreezeCandidate,[string]$OutputDirectory)
if ($WorldFreezeCandidate -and !$StatusSupport) { throw 'WorldFreezeCandidate requires StatusSupport' }
$ErrorActionPreference='Stop'
$env:CARGO_HOME='F:\GU\toolchain\cargo'
$env:RUSTUP_HOME='F:\GU\toolchain\rustup'
$env:RUSTUP_TOOLCHAIN='nightly-x86_64-pc-windows-gnu'
$env:CARGO_TARGET_DIR="$PSScriptRoot\target"
$env:Path="$env:RUSTUP_HOME\toolchains\$env:RUSTUP_TOOLCHAIN\bin;$env:CARGO_HOME\bin;$(Split-Path (Get-Command gcc).Source);$env:Path"
if(!$env:WORKSHOP_CALLER){$env:WORKSHOP_CALLER='Codex'}
Push-Location $PSScriptRoot
try {
 if ($StatusSupport) {
   $pinned = Join-Path $PSScriptRoot 'dist\joint-hit'
   $receipt = Get-Content -Raw (Join-Path $pinned 'readback.json') | ConvertFrom-Json
   $expected = 'aa04390be0adc06bfd34d46d005d5b045aaa997a24793765f28046906abcda1b'
   if ($receipt.artifacts.runtime.sha256 -ne $expected -or
       (Get-FileHash -Algorithm SHA256 -LiteralPath $receipt.artifacts.runtime.path).Hash -ne $expected) {
       throw 'status support must start from the accepted joint FCO1 provider'
   }
   python -B -X utf8 .\state_rules.py --rust-contract .\status_guard.rs
   if($LASTEXITCODE){throw 'status catalog contract'}
   foreach($f in 'crystal_contract.inc','crystal_owner.rs','lib.rs','timing.rs'){
       Copy-Item -LiteralPath (Join-Path $receipt.artifacts.runtime.source $f) -Destination (Join-Path $PSScriptRoot "runtime\src\$f")
   }
   foreach($f in 'api.rs','hunter_clock.rs','cure.rs','independent.rs'){
       Copy-Item -LiteralPath (Join-Path $PSScriptRoot $f) -Destination (Join-Path $PSScriptRoot "runtime\src\$f")
   }
   # Overlay only the two common dispatch seams against the verified joint baseline.
   $libPath = Join-Path $PSScriptRoot 'runtime\src\lib.rs'
   $runtimeSource = [IO.File]::ReadAllText($libPath)
   $clockInstall = '    hunter_clock::install(base);'
   $legacyCandidates = '        rules.retain(|&effect,_|!o.independent.contains_key(&(e.row,effect)));'
   foreach($anchor in @($clockInstall,$legacyCandidates)) {
     if([regex]::Matches($runtimeSource,[regex]::Escape($anchor)).Count -ne 1){throw "FHE1 missing unique compiler overlay: $anchor"}
   }
   $runtimeSource = $runtimeSource.Replace($clockInstall,$clockInstall+[Environment]::NewLine+'    independent::publish_effects();')
   $runtimeSource = $runtimeSource.Replace($legacyCandidates,'        rules.retain(|&effect,_|effect!=independent::fx::TRACK && !o.independent.contains_key(&(e.row,effect)));')
   [IO.File]::WriteAllText($libPath,$runtimeSource,[Text.UTF8Encoding]::new($false))
   if ($WorldFreezeCandidate) {
     # Reuse the canonical runtime's existing single-settle entry points.
     $nl=[string][char]10
     $lib = [IO.File]::ReadAllText($libPath).Replace([Environment]::NewLine,$nl)
     $common = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'runtime.rs')).Replace([Environment]::NewLine,$nl)
     $seams = @(
       @('mod crystal_owner;', '(?ms)^mod crystal_owner;.*?mod world_settlement;'),
       @('    let actor=life.and_then(|_|unsafe{Hunter::from_raw(h)}).filter(|v|v.is_quest());',
         '(?ms)^    #\[cfg\(feature="world-freeze"\)\]\n    let world=if .*?let blast_scope=hunter_clock::blast_runtime::begin_hit\(h,pending\);'),
       @(('    emit(&e);'+$nl+'    if unsafe{Hunter::from_raw(h)}.'),
         '(?ms)^    #\[cfg\(feature="world-freeze"\)\]\n    hunter_clock::blast_runtime::finish_hit[^;]*;\n    emit\(&e\);\n    #\[cfg\(feature="world-freeze"\)\]\n    if let Some\(w\)=world .*?\n    if unsafe\{Hunter::from_raw\(h\)\}\.'),
       @('    independent::publish_effects();', '')
     )
     for($i=0;$i -lt $seams.Count;$i++){
       $from = $seams[$i][0]
       $replace = if ($i -eq 3) {$from+$nl+'    #[cfg(feature="world-freeze")] world_settlement::install();'} else {
         $m = [regex]::Matches($common,$seams[$i][1])
         if ($m.Count -ne 1) { throw "class2 source seam $i" }
         $m[0].Value
       }
       if ([regex]::Matches($lib,[regex]::Escape($from)).Count -ne 1) { throw "class2 target seam $i" }
       $lib=$lib.Replace($from,$replace)
     }
     [IO.File]::WriteAllText($libPath,$lib,[Text.UTF8Encoding]::new($false))
   }
   $out = Join-Path $PSScriptRoot $(if($WorldFreezeCandidate){'dist\world-freeze'}else{'dist\status-support'})
   if ($OutputDirectory) { $out = Join-Path $PSScriptRoot $OutputDirectory }
   New-Item -ItemType Directory -Force -Path $out | Out-Null
   $modPath = Join-Path $out 'mods\00-frontier-hunter-support\romfs\nativeNX\plugins'
   New-Item -ItemType Directory -Force -Path $modPath | Out-Null
   $binary = Join-Path $modPath 'frontier_hunter_runtime.nro'
   $beforeLayout = Join-Path $out 'frontier_hunter_runtime.nro'
   if ((Test-Path -LiteralPath $beforeLayout) -and !(Test-Path -LiteralPath $binary)) {
       # One-file move inside this candidate only. No games/mods paths touched.
       Move-Item -LiteralPath $beforeLayout -Destination $binary
   }
   Push-Location runtime
   try {
       $featureArgs = if($WorldFreezeCandidate){ @('--features','world-freeze') }else{ @() }
       cargo -Zjson-target-spec build --offline --locked --release --quiet @featureArgs
       if($LASTEXITCODE){throw 'status support build'}
       & 'F:\GU\toolchain\pack\target\release\gu-pack.exe' "$env:CARGO_TARGET_DIR\armv7a-none-eabi\release\libfrontier_hunter_runtime.so" $binary
       if($LASTEXITCODE){throw 'status support pack'}
   } finally {Pop-Location}
   $arcSource = Join-Path $PSScriptRoot 'dist\status-support\optional-unregistered-resources\zenith_crystal_paralysis.arc'
   $data = Join-Path $out 'mods\00-frontier-hunter-support\romfs\nativeNX\arc\dongshu'
   New-Item -ItemType Directory -Force -Path $data | Out-Null
   $arc = Join-Path $data 'zenith_crystal_paralysis.arc'
   Copy-Item -LiteralPath $arcSource -Destination $arc
   $sleepSource = Join-Path $PSScriptRoot 'dist\status-support\optional-unregistered-resources\zenith_heavy_sleep.arc'
   $sleep = Join-Path $data 'zenith_heavy_sleep.arc'
   Copy-Item -LiteralPath $sleepSource -Destination $sleep
   $argsJoint=@('--joint',$binary,(Join-Path $PSScriptRoot 'runtime\src'),'--effect-api','--effect-archive',$arc,'--sleep-archive',$sleep)
   $argsJoint+=@("--water-elf", "$env:CARGO_TARGET_DIR\armv7a-none-eabi\release\libfrontier_hunter_runtime.so")
   if($WorldFreezeCandidate){
     $absoluteArc = Join-Path $data 'absolute_freeze_fx.arc'
     Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'assets\absolute_freeze_fx.arc') -Destination $absoluteArc
     $argsJoint+=@('--world-freeze-api','--absolute-freeze-archive',$absoluteArc)
     Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'assets\zenith_thunder_fx.arc') -Destination $data
     Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'assets\zenith_thunder_common.arc') -Destination $data
     foreach ($asset in 'magnetism_rukodiora', 'magnetism_leviore', 'magnetism_gougarf', 'magnetism_sound', 'magnetism_type19') {
       Copy-Item -LiteralPath (Join-Path $PSScriptRoot "assets\$asset.arc") -Destination $data
     }
   }
   foreach($role in 'mi_ru','unknown_23605','frontier_skills') {
       $c = $receipt.artifacts.$role
       if ((Get-FileHash -Algorithm SHA256 -LiteralPath $c.path).Hash -ne $c.sha256) {throw "changed joint consumer $role"}
       $argsJoint+=@('--consumer',$role,$c.path,$c.source)
   }
   python -B -X utf8 .\verify.py @argsJoint | Tee-Object -FilePath (Join-Path $out 'readback.json')
   if($LASTEXITCODE){throw 'status support joint readback'}
   return
 }
 if (!(Test-Path -LiteralPath .\status_guard.rs)) {
   python -B -X utf8 .\state_rules.py --rust-contract .\status_guard.rs
   if($LASTEXITCODE){throw 'status catalog contract'}
 }
 python -B -X utf8 'F:/MHF cn/equipment_workshop/tool_activity.py' --caller $env:WORKSHOP_CALLER --task 'GU FHR1' -- python -B -X utf8 prepare.py
 if($LASTEXITCODE){throw 'prepare'}
 New-Item -ItemType Directory -Force -Path dist | Out-Null
 foreach($name in 'frontier_hunter_runtime','mi_ru','unknown_23605','frontier_skills'){
   $proj=if($name -eq 'frontier_hunter_runtime'){'runtime'}else{$name.Replace('_','-')+'/plugin'}
   Push-Location $proj
   try{
     cargo -Zjson-target-spec build --offline --locked --release --quiet
     if($LASTEXITCODE){throw $name}
     & 'F:\GU\toolchain\pack\target\release\gu-pack.exe' "$env:CARGO_TARGET_DIR\armv7a-none-eabi\release\lib$name.so" "$PSScriptRoot\dist\$name.nro"
     if($LASTEXITCODE){throw $name}
   } finally {Pop-Location}
 }
 python -B -X utf8 verify.py
 if($LASTEXITCODE){throw 'static readback'}
} finally {Pop-Location}

