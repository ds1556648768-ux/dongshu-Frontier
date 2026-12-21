from common import *
import re,shutil,subprocess,importlib.util

def replace(s,a,b):
    check(s.count(a)==1,'host source changed: '+a[:100])
    return s.replace(a,b)

def build(c,out):
    src=GU/c['host']
    # Build outside both live projects. ASCII path for the GNU cross tools.
    import tempfile
    tmp=tempfile.TemporaryDirectory(dir=GU/'toolchain',prefix='port-host-')
    with tmp as raw:
        dest=Path(raw)
        for name in ['src','link','generated','.cargo']:
            if (src/name).exists(): shutil.copytree(src/name,dest/name)
        for p in src.iterdir():
            if p.is_file() and p.suffix in ('.json','.rs','.toml','.lock','.bin'):
                shutil.copy2(p,dest/p.name)
        script=dest/'build.rs'
        script.write_text(replace(script.read_text(),'std::env::var("CARGO_MANIFEST_DIR").unwrap()', 'r"'+src.as_posix()+'"'))
        manifest=dest/'Cargo.toml'
        text=manifest.read_text()
        text=re.sub(r'path\s*=\s*"(\.\./[^"]+)"',lambda m:'path="'+(src/m[1]).resolve().as_posix()+'"',text)
        manifest.write_text(text)
        path=Path(sys.argv[1]).with_suffix('.py')
        spec=importlib.util.spec_from_file_location('adapter',path)
        adapter=importlib.util.module_from_spec(spec)
        spec.loader.exec_module(adapter)
        adapter.attach(c,out,dest/'src',replace)
        env=dict(os.environ,CARGO_TARGET_DIR=str(GU/'toolchain'/('build-'+out.name+'-port')))
        subprocess.run(['cargo','build','--offline','--release','--locked',*c.get('args',[])],cwd=dest,env=env,check=True)
        lib=Path(env['CARGO_TARGET_DIR'])/'armv7a-none-eabi/release'/c['library']
        check(lib.read_bytes()[:4]==b'\x7fELF','ARM module')
        shutil.copy2(lib,out/lib.name)
        nro=out/(out.name+'-isolated.nro')
        subprocess.run([GU/'toolchain/pack/target/release/gu-pack.exe',lib,nro],check=True)
        raw=nro.read_bytes()
        check(raw[16:20]==b'NRO0' and struct.unpack_from('<I',raw,24)[0]==len(raw),'NRO header')
        print('isolated ARM',lib.name,lib.stat().st_size,'NRO0',len(raw))

if __name__=='__main__':
    run(build)
