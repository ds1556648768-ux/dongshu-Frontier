"""Build the single existing FZ renderer with a paired scale lane on marked assets."""
from common import *
from host import replace
import shutil,subprocess
def build(c,out):
    base=GU/c['sdk']
    dest=out/'mhfz-sdk'
    shutil.copytree(base/'src',dest/'src',dirs_exist_ok=True)
    shutil.copy2(base/'Cargo.lock',dest/'Cargo.lock')
    manifest=replace((base/'Cargo.toml').read_text(),'../mhgu-sdk',(base.parent/'mhgu-sdk').as_posix())
    (dest/'Cargo.toml').write_text(manifest)
    p=dest/'src/effects/model.rs'
    s=p.read_text()
    marker='        let result = original(generator, node);'
    s=replace(s,marker,marker+"""
        // A9A280 writes the current scale from the native birth samples.
        // A94C10 blends lanes even between paired ticks. Hold only XYZ,
        // leaving travel, alpha, rotation and the GU release path intact.
        if result == 1 {
            let params = read::<u32>(generator, 52);
            if matches(params) && read::<[u8;3]>(params,116)==*b"FZR"
                && read::<u8>(params,119)&0x82==0x80 {
                let lane=(read::<u32>(node,12)>>20)&16;
                let scale=read::<[f32;3]>(node,208+lane);
                ((node+208+(lane^16)) as *mut [f32;3]).write_unaligned(scale);
            }
        }""")
    p.write_text(s)
    target=GU/'toolchain/build-mandatory-port'
    r=subprocess.run(['cargo','build','--offline','--locked','--release','--message-format=json-render-diagnostics',
        '-Zjson-target-spec','-Zbuild-std=core,alloc','-Zbuild-std-features=compiler-builtins-mem',
        '--target',str(GU/c['target']),'--target-dir',str(target)],cwd=dest,stdout=subprocess.PIPE,check=True)
    lib,=[Path(f) for line in r.stdout.splitlines() if (m:=json.loads(line)).get('reason')=='compiler-artifact' and m['target']['name']=='mhfz_sdk' for f in m['filenames'] if f.endswith('.rlib')]
    check(lib.read_bytes()[:8]==b'!<arch>\n','ARM SDK')
    shutil.copy2(lib,out/'libmhfz_sdk.rlib')
    print('single renderer',lib.stat().st_size)
if __name__=='__main__':run(build)
