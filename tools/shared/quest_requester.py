"""Preserve team ARC member order and other messages when setting owner requester."""
from hashlib import sha256
from pathlib import Path, PureWindowsPath
import struct
import sys

TEAM = Path(__file__).resolve().parents[1] / "mhgu-mods" / "tools"
if str(TEAM) not in sys.path:
    sys.path.insert(0, str(TEAM))
from frontier_quest import MESSAGE, EXT, LINK, archive, members, quest_messages

DISPLAY = {"chS":"\u51bb\u6811","chT":"\u51bb\u6811"}
LANGUAGES = {"chS","chT","eng","fre","ger","ita","spa"}

class _ExistingArc:
    def __init__(self, raw): self.raw=raw
    def read_bytes(self): return self.raw

def pathname(name):
    path=PureWindowsPath(name)
    if path.anchor or ".." in path.parts:
        raise ValueError("unsafe quest resource path")
    return Path(*path.parts).with_suffix(".gmd").as_posix()

def replacement(arc, find_loose, quest_id):
    rows = list(members(arc))
    ext, = [u() for _,k,_,_,u in rows if k==EXT]
    if struct.unpack_from("<I",ext,12)[0]!=quest_id:
        raise ValueError(f"wrong EXT for {quest_id}")
    official_paths=[name for name,k,_,_,_ in rows if k==MESSAGE]
    if len(official_paths)!=len(LANGUAGES) or {n.split("\\",1)[0] for n in official_paths}!=LANGUAGES:
        raise ValueError(f"unhandled language layout for {quest_id}")
    previous={}
    after={}
    loose={}
    for n,k,_,_,unpack in rows:
        if k!=MESSAGE: continue
        raw=unpack()
        rel=pathname(n)
        supplied=find_loose(rel)
        if supplied is not None and supplied!=raw:
            raise ValueError(f"loose/ARC requester disagreement: {rel}")
        at,fields=quest_messages(raw)
        lang=n.split("\\",1)[0]
        previous[lang]=fields[1]
        new=DISPLAY.get(lang,"Dongshu")
        if fields[1]==new: continue
        parts=raw[at:].split(bytes(1))
        if parts[1].decode("utf-8")!=fields[1]:
            raise ValueError(f"GMD requester parser mismatch: {n}")
        parts[1]=new.encode("utf-8")
        data=bytes(1).join(parts)
        header=bytearray(raw[:at])
        struct.pack_into("<I",header,32,len(data))
        whole=bytes(header)+data
        _,check=quest_messages(whole)
        if check[1]!=new or check[:1]+check[2:]!=fields[:1]+fields[2:]:
            raise ValueError(f"changed another field in {n}")
        after[n]=whole
        if supplied is not None: loose[rel]=whole
    if not after: return {},previous
    updated=archive(_ExistingArc(arc),lambda n,k,u:(n,after[n]) if k==MESSAGE and n in after else None)
    fresh=list(members(updated))
    if len(rows)!=len(fresh): raise ValueError("ARC member count changed")
    for (n,k,flags,packed,un),(nn,kk,ff,pp,uu) in zip(rows,fresh,strict=True):
        if (n,k)!=(nn,kk): raise ValueError("ARC member order changed")
        if n not in after and (flags!=ff or bytes(packed)!=bytes(pp) or un()!=uu()):
            raise ValueError(f"changed unrelated ARC member {n}")
        if n in after and uu()!=after[n]: raise ValueError(f"lost GMD update {n}")
    return {"loc/arc/quest/q%d.arc"%quest_id:updated, **loose},previous

def changes_from_files(files, quest_id):
    key="loc/arc/quest/q%d.arc"%quest_id
    return replacement(files[key],files.get,quest_id)[0]

def changes_from_tree(native, quest_id):
    native=Path(native)
    def get(rel):
        p=native/rel
        return p.read_bytes() if p.is_file() else None
    return replacement((native/f"loc/arc/quest/q{quest_id}.arc").read_bytes(),get,quest_id)

def apply_requester(native,quest_id):
    changes,_=changes_from_tree(native,quest_id)
    for rel,payload in changes.items():
        (Path(native)/rel).write_bytes(payload)
    return list(changes)

