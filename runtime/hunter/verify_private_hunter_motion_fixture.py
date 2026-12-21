"""Static/made-up clips and rigs only. No game files, no runtime load."""
import argparse
import json
from pathlib import Path
import struct
import subprocess

from convert_private_hunter_motion import convert

PAIRS=((0,46,2,46),(0,47,2,47))
FIXTURE_KEY=r"player\mot\fixture_hunter\pairing"


def block(kind,count,b):
    return struct.pack('<3I',kind,count,12+len(b))+b


def rig(translated):
    nodes=[block(0,1,struct.pack('<I',0))]
    for i in range(21):
        parent=-1 if i==0 else 0
        child=1 if i==0 else -1
        sibling=i+1 if 0<i<20 else -1
        tag=0 if i<9 else 1
        v=struct.pack('<4i12f2I',i,parent,child,sibling,
                      1.,1.,1.,1.,0.,0.,0.,0.,
                      float(i==2 and translated),0.,0.,1.,0,tag)
        nodes.append(block(0x40000002,1,v.ljust(256,b'\0')))
    return block(0xc0000000,len(nodes),b''.join(nodes))


def curve(axis,span,first,last):
    return block(0x80120000|(1<<axis),2,struct.pack('<8h',first,0,0,0,last,span-1,0,0))


def motion(count,span,loop,high):
    tracks=[]
    for n in range(count):
        channels=[]
        if high or n:
            channels.append(curve(3+(n%3),span,5+n,(113 if high else 42)+n))
        if not high and n==1:
            channels.append(curve(6,span,0,64))
        tracks.append(block(0x40000002,len(channels),b''.join(channels)))
    return (struct.pack('<IIIIf',0x80000002,count,20+sum(map(len,tracks)),
                        int(loop is not None),loop or 0)+b''.join(tracks))


def bank(unequal_wrap=False):
    copied={
        (0,46):motion(9,9,2,False), (2,46):motion(12,7,3 if unequal_wrap else 2,True),
        (0,47):motion(9,8,None,False), (2,47):motion(12,11,None,True),
    }
    sizes=(50,1,50,1,0)
    b=bytearray(8*len(sizes)+4*sum(sizes))
    table=8*len(sizes)
    for g,n in enumerate(sizes):
        struct.pack_into('<II',b,g*8,n,table)
        for s in range(n):
            a=copied.get((g,s))
            struct.pack_into('<I',b,table+4*s,len(b) if a else 0xffffffff)
            if a: b.extend(a)
        table+=4*n
    return b


def check(dest):
    dest=dest.resolve()
    dest.mkdir(parents=True)
    a=dest/'synthetic-motion.aan'
    b=dest/'synthetic-male.fskl'
    c=dest/'synthetic-female.fskl'
    a.write_bytes(bank())
    b.write_bytes(rig(False))
    c.write_bytes(rig(True))
    good=convert(a,b,c,PAIRS,dest/'output-fixture',FIXTURE_KEY,True)
    layout={r['slot']:(r['frames'],r['loop'],r['tracks']) for r in good['slots']}
    assert layout=={0:(11,2,21),1:(11,None,21),128:(11,2,21),129:(11,None,21)},layout
    negatives=[]
    wrong_loop=dest/'synthetic-bad-loop.aan'
    wrong_loop.write_bytes(bank(True))
    for tag,src,pairs,word in (
        ('swapped_layers',a,[(2,46,0,46),(0,47,2,47)],'wrong native clip layer'),
        ('missing_slot',a,[(0,49,2,46),(0,47,2,47)],'empty native clip slot'),
        ('loop_mismatch',wrong_loop,PAIRS,'different loop semantics'),
    ):
        out=dest/tag
        try:
            convert(src,b,c,pairs,out,FIXTURE_KEY,True)
        except subprocess.CalledProcessError as err:
            assert word in err.stderr and not out.exists(),(tag,err.stderr)
            negatives.append(tag)
        else:
            raise AssertionError(f"{tag} was not rejected")
    try:
        convert(a,b,c,PAIRS,dest/'must-not-exist',r"player\mot\dongshu_freeze\hunter",True)
    except ValueError:
        assert not (dest/'must-not-exist').exists()
        negatives.append('fixture_cannot_use_runtime_key')
    else:
        raise AssertionError("fixture used the real resource key")
    result=dict(output=good,rejected=negatives)
    (dest/'fixture-check.json').write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8')
    print(json.dumps(result,indent=2))


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('output',type=Path)
    check(p.parse_args().output)
