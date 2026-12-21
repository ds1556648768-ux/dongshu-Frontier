"""Configure the unchanged team-backed mixer for verified original hunter motion profiles.
Plain native MOT inputs only; private offline ARC only; no gameplay registration."""
from hashlib import sha256
from pathlib import Path
import argparse
import json
import os
import struct
import subprocess
import sys
import tempfile

ROOT=Path(__file__).resolve().parent
BASE=ROOT.parent/'mi-ru/crystal-motion-port'
TEAM=ROOT.parent/'mhgu-mods'
OUT=ROOT/'dist/status-support/optional-unregistered-resources'
MEMBER=r'player\mot\dongshu_zenith\crystal_paralysis'
RAW={
    201:'31bfeb4d2d45d7507dc3c079b49b62ae1fd3f5f9ef29f2e73bd1cd6450ee71cd',
    301:'91142ed813b8a5d00d6ad1a83058c54867b98e3032c8a49e2991f56f82341719',
}
SLEEP = (
    (235, 0, 'a5033018f851b5d6249d8ed7de3b424a7bf3ab194c82f055c86dc955e591ba1b', 'b49baa81a1ebf36f619ea1f77a8aafedadd60b9dc498b4f2a9fa93681f07243b'),
    (210, 168, 'c2f459ad73ba213f9c795acf19a01b092d51f44048acda2211ee70b038cb8295', 'b75d2c7227fa4cdaf4f10575393694ba29e40ec507a4456485761df5c6c13fa5'),
    (207, None, '10d65af140621cecf9f029be6ce5e76ebc947ecb4663a139e9e75a9cb0b0219a', '875966e7ab22f2e0cb3f21ad38da9b442ac40ebc01cd7060437ab5c5b5e34f26'),
    (209, None, '0606fee16a0f4fe147da06ec90765bc9bf355c8e73722eda68dedcd6a87af997', 'eefdac8295b7962d5adea92c15e80c25222290da2629cb13d26155f07f089202'),
    (216, None, '2ed835bdaf580fe11f4c0be234f3aa1200f91243c8e72c74aae3265d42607d93', 'cd433bf65944850ef230783a40c3bc682af955f72eae7e25b52b6cc34c02cb6c'),
    (292, None, '13a23d0092c1d4bd731e723aa6434260ae9d2bb0527395cfa1ca39d71fa0b7ae', 'f6194e9fcbf1ba4c47f6c2bb948cd0f74ee129cc9b0e2b640df061af660be1f4'),
    (290, 80, '5b6bef2d5e2bd160e8e13a5bd7cd838657d86418b6a2fe607ee17f581ee8fe8f', 'aa3f3c66f4a3477328a7a783eeb3969049866c37e7846f45371b88d3408fa621'),
)
PROFILES = {
    'paralysis': ('zenith_crystal_paralysis', MEMBER,
                  [(201,None,RAW[201],RAW[301])], '2:222 decimal / 0xDE'),
    'sleep': ('zenith_heavy_sleep', r'player\mot\dongshu_sleep\heavy_sleep',
              SLEEP, '818143F0 deep-sleep native action (235→210→207 standing)'),
}

def digest(blob):return sha256(blob).hexdigest()
def replace(text,a,b):
    if text.count(a)!=1:raise ValueError(f'existing converter source seam changed: {a}')
    return text.replace(a,b,1)

def convert(a,b,dat,profile="paralysis",out=OUT):
    name,member,pairs,source=PROFILES[profile]
    expected={m+i*100:(n,loop,p[i]) for m,loop,*p in pairs for i,n in enumerate((9,12))}
    count=128+len(pairs)
    workshop=next((p/'equipment_workshop' for p in dat.parents if (p/'equipment_workshop/hunter_motion.py').is_file()),None)
    if workshop is None:raise ValueError('missing existing workshop MOT reader')
    sys.path.insert(0,str(workshop))
    from hunter_motion import unpack_parts
    current={}
    for path in (a,b):
        blob=path.read_bytes()
        bank=unpack_parts(blob)
        if [len(v) for v in bank]!=[100,100,100,100,105,105,45,45,80,80,0]:
            raise ValueError(f'{path}: not the original plain MOT directory')
        for motion,(n,expected_loop,dig) in expected.items():
            raw=bank[motion//100][motion%100]
            magic,tracks,length,loop,start=struct.unpack_from('<IIIIf',raw)
            if ((magic,tracks,length,loop)!=(0x80000002,n,len(raw),int(expected_loop is not None))
                or (expected_loop is not None and start!=expected_loop) or digest(raw)!=dig):
                raise ValueError(f'{path}: original plain slot {motion} differs')
        current[str(path)]=digest(blob)
    with tempfile.TemporaryDirectory(prefix='gu-verified-hunter-motion-') as tmp:
        tmp=Path(tmp)
        (tmp/'src').mkdir()
        for build_file in ('Cargo.toml','build.rs'):
            txt=(BASE/build_file).read_text(encoding='utf8').replace('../../mhgu-mods',TEAM.as_posix())
            (tmp/build_file).write_text(txt,encoding='utf8')
        (tmp/'Cargo.lock').write_bytes((BASE/'Cargo.lock').read_bytes())
        orig=(BASE/'src/main.rs').read_text(encoding='utf8')
        src=replace(orig,
            'const PAIRS: [(usize,usize);7]=[(1,101),(39,139),(407,507),(213,313),\n'
            '                                (214,314),(206,306),(207,307)];',
            f'const PAIRS: [(usize,usize);{len(pairs)}]=['
            +','.join(f'({m},{m+100})' for m,*_ in pairs)+'];' )
        if src.count('135')!=5:raise ValueError(f'validate converter header seams: {src.count("135")}')
        src=src.replace('135',str(count))
        src=replace(src,'populated == [0, 1, 2, 3, 4, 5, 6, 128, 134]',
                    f'populated.starts_with(&{list(range(len(pairs)))!r}) && '
                    f'populated.iter().skip({len(pairs)}).all(|slot| (128..{count}).contains(slot))')
        src=replace(src,r'player\mot\dongshu_crystal\body',member)
        (tmp/'src/main.rs').write_text(src,encoding='utf8')
        target=Path.home()/'gu-verified-hunter-motion-target'
        env={**os.environ,'CARGO_TARGET_DIR':str(target)}
        subprocess.run(['cargo','build','--locked','--offline','--release'],cwd=tmp,env=env,check=True)
        exe=target/'release/mi-ru-crystal-motion-port.exe'
        lmt=tmp/'paralysis.lmt'
        arc=tmp/f'{name}.arc'
        lines=subprocess.check_output([exe,a,b,dat,lmt],cwd=tmp,env=env,text=True,encoding='utf8')
        packed=subprocess.check_output([exe,'--pack-arc',lmt,arc],cwd=tmp,env=env,text=True,encoding='utf8')
        raw=lmt.read_bytes()
        if struct.unpack_from('<4sHH',raw)!=(b'LMT\0',67,count):raise ValueError('LMT header')
        clips=[]
        for i,off in enumerate(struct.unpack_from(f'<{count}I',raw,8)):
            if not off:continue
            tracks,frames,loop=struct.unpack_from('<3I',raw,off+4)
            motion,wrap,*_=pairs[i%128]
            if frames<=0 or loop!=(0xffffffff if wrap is None else wrap) or tracks!=21:
                raise ValueError('unexpected visual fragment')
            clips.append(dict(slot=i,tracks=tracks,frames=frames,loop=wrap is not None,
                              restart=wrap,source_lower=motion,source_upper=motion+100))
        if [c['slot'] for c in clips if c['slot']<128]!=list(range(len(pairs))):
            raise ValueError('missing main pose')
        result=arc.read_bytes()
        if result[:4]!=b'ARC\0' or struct.unpack_from('<HH',result,4)!=(17,1):raise ValueError('ARC structure')
        if member.encode()+b'\0' not in result:raise ValueError('wrong private member')
        out.mkdir(parents=True,exist_ok=True)
        dest=out/arc.name
        dest.write_bytes(result)
        assert dest.read_bytes()==result
        receipt={'status':'original native action resources; runtime admission verified separately',
           'source_action':source,'source_slot_hashes':{m:dig for m,(_,_,dig) in expected.items()},
           'plain_mot_sha256':current,'source_move_frames':lines.splitlines()[:-1],
           'archive_path':dest.name,'archive_sha256':digest(result),'archive_bytes':len(result),
           'archive_member':member,'lmt_sha256':digest(raw),'clips':clips,
           'reused_converter_src_sha256':digest(orig.encode()),'reader_check':packed.splitlines(),
           'installed':False,'runtime_activation':False}
        (out/f'{name.replace(chr(95),chr(45))}-readback.json').write_text(json.dumps(receipt,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
        return receipt

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('original_plain',type=Path);p.add_argument('comparator_plain',type=Path);p.add_argument('dat',type=Path)
    p.add_argument('--profile',choices=tuple(PROFILES),default='paralysis')
    p.add_argument('--out',type=Path,default=OUT)
    a=p.parse_args()
    print(json.dumps(convert(a.original_plain.resolve(),a.comparator_plain.resolve(),a.dat.resolve(),a.profile,a.out.resolve()),ensure_ascii=False,indent=2))