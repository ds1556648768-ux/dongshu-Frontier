"""Display names for GU quest monster slots. Names never affect the exported EXT."""
from collections import defaultdict
import struct
from pathlib import Path
import zlib

# GU 1.4 main.elf 6a2a1122..., native species→layout table (0x1597EA4, 137 rows).
# Retail Hunter's Notes (0x162D9F0, 123 rows) independently agrees on shared rows.
LAYOUT = {1: 0,
 2: 3,
 3: 6,
 4: 112,
 5: 113,
 7: 114,
 8: 7,
 9: 8,
 10: 9,
 11: 10,
 12: 116,
 13: 117,
 14: 11,
 15: 12,
 16: 13,
 17: 14,
 18: 15,
 19: 17,
 20: 19,
 21: 121,
 22: 20,
 23: 21,
 24: 23,
 25: 24,
 27: 25,
 30: 26,
 32: 27,
 33: 29,
 34: 122,
 36: 30,
 37: 31,
 38: 33,
 42: 123,
 43: 34,
 44: 124,
 45: 36,
 46: 38,
 47: 39,
 49: 40,
 50: 41,
 55: 42,
 56: 43,
 57: 44,
 58: 46,
 60: 47,
 61: 49,
 62: 51,
 63: 52,
 65: 53,
 66: 54,
 67: 56,
 68: 57,
 69: 58,
 70: 126,
 71: 59,
 72: 60,
 76: 61,
 77: 62,
 79: 63,
 80: 64,
 81: 66,
 82: 67,
 83: 68,
 84: 69,
 85: 70,
 86: 132,
 87: 133,
 88: 134,
 269: 118,
 513: 1,
 514: 4,
 525: 119,
 1025: 2,
 1026: 5,
 1031: 115,
 1042: 16,
 1043: 18,
 1044: 120,
 1056: 28,
 1061: 32,
 1069: 37,
 1081: 45,
 1084: 48,
 1085: 50,
 1090: 55,
 1103: 128,
 1104: 65,
 1105: 129,
 1106: 130,
 1107: 131,
 1303: 22,
 1323: 35,
 1343: 125,
 1351: 127,
 4097: 71,
 4098: 72,
 4099: 73,
 4100: 74,
 4101: 75,
 4102: 76,
 4103: 77,
 4104: 78,
 4105: 79,
 4106: 80,
 4107: 81,
 4108: 82,
 4109: 83,
 4110: 84,
 4111: 85,
 4112: 86,
 4113: 135,
 4115: 87,
 4116: 88,
 4117: 89,
 4118: 136,
 4119: 90,
 4121: 91,
 4122: 92,
 4123: 93,
 4130: 94,
 4131: 95,
 4135: 96,
 4136: 97,
 4137: 98,
 4138: 99,
 4140: 100,
 4141: 101,
 4142: 102,
 4143: 103,
 4144: 104,
 4196: 105,
 4197: 106,
 4198: 107,
 4199: 108,
 4200: 109,
 4201: 110,
 4202: 111}


def resource(catalog, relative):
    root=catalog.client
    p=Path(relative)
    layers=[d/'romfs/nativeNX'/p for d in (root/'mods').glob('*') if d.is_dir()]
    present=[f for f in layers if f.is_file() and f.resolve().is_relative_to(root)]
    if len(present)>1:return None
    f=present[0] if present else root/'data/romfs/nativeNX'/p
    if not f.is_file() or not f.resolve().is_relative_to(root) or f.stat().st_size>2_000_000:return None
    return f.read_bytes()


def keyed_gmd(raw):
    if raw is None or len(raw)<41 or raw[:8]!=b'GMD\0\x02\x03\x01\0':return {},()
    count,n,keylen,vallen=struct.unpack_from('<4I',raw,20)
    start=41+struct.unpack_from('<I',raw,36)[0]
    if not 0<count==n<=6000 or start+20*count+1024+keylen+vallen!=len(raw):return {},()
    labels=raw[-keylen-vallen:-vallen]
    vals=raw[-vallen:].split(b'\0')
    if vals[-1]!=b'' or len(vals)!=n+1:return {},()
    vals=tuple(v.decode('utf8') for v in vals[:-1])
    entries={}
    for i in range(count):
        index,_,_,at,_=struct.unpack_from('<5I',raw,start+20*i)
        if index>=n or at>=len(labels) or (at and labels[at-1]!=0):return {},()
        key=labels[at:].split(b'\0',1)[0].decode('ascii')
        if not key or key in entries:return {},()
        entries[key]=index
    return entries,vals


def tables(catalog):
    lang=catalog.lang
    en_keys,en=keyed_gmd(resource(catalog,'eng/GUI/06_msg/monsterName_eng.gmd'))
    local_keys,local=keyed_gmd(resource(catalog,f'{lang}/GUI/06_msg/monsterName_{lang}.gmd'))
    # Chinese builds ship these translated keyed aliases even where GUI/monsterName
    # exists only in English. Join equal resource keys before matching exact names.
    by_name=defaultdict(set)
    if lang in ('chS','chT'):
        for table in ('MonsterDemo','GC_Title_1'):
            a,va=keyed_gmd(resource(catalog,f'eng/table/{table}_eng.gmd'))
            b,vb=keyed_gmd(resource(catalog,f'{lang}/table/{table}_{lang}.gmd'))
            for key in a.keys()&b.keys():
                if va[a[key]] and va[a[key]] in en and vb[b[key]] not in ('','@') and '\n' not in vb[b[key]]:
                    by_name[va[a[key]]].add(vb[b[key]])
    reverse={i:k for k,i in en_keys.items()}
    return en,reverse,local,local_keys,by_name


def display_name(catalog,species):
    idx=LAYOUT.get(species)
    if idx is None:return None
    if not hasattr(catalog,'_monster_name_tables'):
        try:catalog._monster_name_tables=tables(catalog)
        except (OSError,UnicodeError,ValueError,struct.error):catalog._monster_name_tables=((),{},{},{},{})
    en,reverse,local,local_keys,by_name=catalog._monster_name_tables
    key=reverse.get(idx)
    if key is None:return None
    # The retained retail UI string for Atlal_nest is blank. Display a
    # descriptive workshop label for this separate actor, not an official name.
    if species==87 and key=='Atlal_nest':
        return {'chS':'阁螳螂（墟城形态）','chT':'閣螳螂（墟城形態）'}.get(catalog.lang,'Ahtal-Ka (nest form)')
    if key in local_keys:
        name=local[local_keys[key]]
        if name and name!='@' and '\n' not in name:return name
    name=en[idx]
    translated=by_name.get(name,())
    if len(translated)==1:return next(iter(translated))
    if not name or name=='@' or name.lower().startswith('dummy'):return None
    return name

