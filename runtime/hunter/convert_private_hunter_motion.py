"""Explicitly paired plain hunter MOT/AAN to GU LMT/ARC; never opens containers.

Input: one or more --pair LOWER_GROUP:LOWER_SLOT:UPPER_GROUP:UPPER_SLOT.
Use --synthetic for isolated fixtures: then only a non-runtime archive key is emitted.
"""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile

from reuse_original_hunter_motion import BASE, TEAM


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def selection(text):
    indices = tuple(map(int, text.split(":")))
    if len(indices) != 4 or not all(0 <= v < 256 for v in indices):
        raise argparse.ArgumentTypeError("expected LOWER_GROUP:LOWER_SLOT:UPPER_GROUP:UPPER_SLOT")
    return indices


def convert(mot, male, female, pairs, out, member, synthetic=False):
    if not pairs or len(pairs) > 128 or len(set(pairs)) != len(pairs):
        raise ValueError("require nonempty, explicit distinct clip pairs")
    flat = [v for a,b,c,d in pairs for v in ((a,b),(c,d))]
    if len(set(flat)) != len(flat):
        raise ValueError("the same source slot cannot supply multiple layers")
    if synthetic:
        if member != r"player\mot\fixture_hunter\pairing":
            raise ValueError("synthetic artifacts must use the reserved fixture-only member")
    elif not re.fullmatch(r"player\\mot\\[a-z0-9_]+\\[a-z0-9_]+", member):
        raise ValueError("use a private hunter motion member name")
    if out.exists():
        raise ValueError(f"output must be new: {out}")
    out.parent.mkdir(parents=True, exist_ok=True)
    orig = (BASE/'src/main.rs').read_text(encoding='utf-8')
    start = orig.index('fn pair(')
    end = orig.index('\nfn run()', start)
    # Same vetted bake/bind, loop handling, validation, and team merge.
    pair_code = orig[start:end]
    rs = Path(__file__).with_name('private_hunter_motion.rs').read_text(encoding='utf-8')
    assert rs.count('// PAIRED_MIXER_SEAM') == 1
    rs = rs.replace('// PAIRED_MIXER_SEAM', pair_code)
    with tempfile.TemporaryDirectory(prefix='gu-plain-hunter-pairs-',dir=out.parent) as tmp:
        tmp = Path(tmp)
        (tmp/'src').mkdir()
        for name in ('Cargo.toml','build.rs'):
            text = (BASE/name).read_text(encoding='utf-8').replace('../../mhgu-mods',TEAM.as_posix())
            (tmp/name).write_text(text, encoding='utf-8')
        (tmp/'Cargo.lock').write_bytes((BASE/'Cargo.lock').read_bytes())
        (tmp/'src/main.rs').write_text(rs, encoding='utf-8')
        target = Path.home()/'gu-verified-hunter-motion-target'
        env = {**os.environ,'CARGO_TARGET_DIR':str(target)}
        subprocess.run(['cargo','build','--locked','--offline','--release'],cwd=tmp,env=env,check=True)
        exe = target/'release/mi-ru-crystal-motion-port.exe'
        lmt, arc = tmp/'hunter.lmt', tmp/'hunter.arc'
        proc=subprocess.run([exe,mot,male,female,lmt,arc,member,
                            *(':'.join(map(str,p)) for p in pairs)],
                            cwd=tmp,env=env,check=True,capture_output=True,text=True,encoding='utf-8')
        b = lmt.read_bytes()
        count = 128+len(pairs)
        if struct.unpack_from('<4sHH',b)!=(b'LMT\0',67,count):
            raise ValueError('LMT header does not match private slot layout')
        slots=[]
        for i,off in enumerate(struct.unpack_from(f'<{count}I',b,8)):
            if not off:
                continue
            tracks,frames,loop=struct.unpack_from('<3I',b,off+4)
            assert i%128 < len(pairs) and frames>0 and tracks>=3
            slots.append(dict(slot=i, tracks=tracks, frames=frames,
                              loop=None if loop==0xffffffff else loop))
        assert [v['slot'] for v in slots if v['slot']<128]==list(range(len(pairs)))
        receipt=dict(synthetic_only=synthetic,runtime_activated=False,installed=False,
                     source_mot_sha256=digest(mot), source_rig_sha256=[digest(male),digest(female)],
                     source_pairs=pairs,source_and_bake_readback=proc.stdout.splitlines(),
                     lmt_sha256=digest(lmt),arc_sha256=digest(arc),arc_member=member,slots=slots)
        out.mkdir()
        for p in (lmt,arc):
            dest=out/p.name
            dest.write_bytes(p.read_bytes())
            assert digest(dest)==digest(p)
        (out/'readback.json').write_text(json.dumps(receipt,indent=2)+'\n',encoding='utf-8')
    return receipt


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('motion','male_rig','female_rig','output'):
        p.add_argument(name,type=Path)
    p.add_argument('--pair',action='append',type=selection,required=True)
    p.add_argument('--member',required=True)
    p.add_argument('--synthetic',action='store_true')
    a=p.parse_args()
    receipt=convert(a.motion.resolve(),a.male_rig.resolve(),a.female_rig.resolve(),a.pair,
                    a.output.resolve(),a.member,a.synthetic)
    print(json.dumps(receipt,indent=2))


if __name__=='__main__':
    main()
