"""Assemble the existing A overlay and read back actual bytes, never the client."""
from pathlib import Path
from hashlib import sha256
import json,math,re,shutil,struct,sys
A=Path(__file__).resolve().parent
GU=A.parent.parent
sys.path.insert(0,str(GU/"mhgu-mods/tools"))
from frontier_quest import members
from build_tables_a import TEXT
BASE=A.parent/"dist/2-frontier-skills/romfs/nativeNX"
OUT=A/"dist/a-data/romfs/nativeNX"
PLUGIN=A/"dist/frontier_skills.t142.STAGING-ONLY.nro"
def digest(p):return sha256(p.read_bytes()).hexdigest()
def fields(data):
    n,sz=struct.unpack_from("<I4xI",data,24)
    strings=data[-sz:-1].split(b"\0")
    assert len(strings)==n
    return strings
def arc(path):return {(n.replace("\\","/"),t):get()for n,t,_,_,get in members(path.read_bytes())}
def compare_manifest():
    langs=["chS","chT","eng","fre","ger","ita","spa"]
    changed=[]
    for name in ("decoData.deco","decoCreate.dcd","skillTypeData.skt","skillData.skd"):
        assert (BASE/"table"/name).read_bytes()==(OUT/"table"/name).read_bytes(),name
    for name in ("loc/arc/resident.arc","arc/facility/blacksmith.arc"):
        assert arc(BASE/name)==arc(OUT/name),name
    for lang in langs:
        rel=Path(lang)/"table"
        inner_old=arc(BASE/lang/f"arc/resident_{lang}.arc")
        inner_new=arc(OUT/lang/f"arc/resident_{lang}.arc")
        changes=set()
        assert inner_old.keys()==inner_new.keys()
        for table, slots in (("skillData",set(range(333,341))),("skillTypeData",{210,211,212,213,215,216})):
            name=f"{table}_{lang}"
            old=fields((BASE/rel/(name+".gmd")).read_bytes())
            new=fields((OUT/rel/(name+".gmd")).read_bytes())
            assert len(old)==len(new)
            assert {i for i,(a,b) in enumerate(zip(old,new))if a!=b}=={2*i+1 for i in slots},(lang,table)
            if table=="skillData":
                for i,effect in enumerate((333,334,335,336,337,339,340)):
                    assert new[2*effect+1].decode()==TEXT[i]
                assert b"30%" in new[2*338+1]
            member,= [k for k in inner_new if k[0]==f"{lang}/table/{name}"]
            assert inner_new[member]==(OUT/rel/(name+".gmd")).read_bytes()
            changes.add(member)
        assert {key for key in inner_old if inner_old[key]!=inner_new[key]}==changes
        assert (BASE/rel/f"itemData_{lang}.gmd").read_bytes()==(OUT/rel/f"itemData_{lang}.gmd").read_bytes()
    fx=Path("arc/frontier/thunder.arc")
    assert (BASE/fx).is_file()
    (OUT/fx).parent.mkdir(exist_ok=True,parents=True)
    shutil.copy2(BASE/fx,OUT/fx)
    plugin=OUT/"plugins/frontier_skills.nro"
    plugin.parent.mkdir(exist_ok=True,parents=True)
    shutil.copy2(PLUGIN,plugin)
    assert plugin.read_bytes()==PLUGIN.read_bytes()
    return sorted(str(p.relative_to(OUT)).replace("\\","/")for p in OUT.rglob("*") if p.is_file() and
                  (not (BASE/p.relative_to(OUT)).exists() or digest(BASE/p.relative_to(OUT))!=digest(p)))
if __name__=="__main__":
    n=PLUGIN.read_bytes()
    assert n[16:20]==b"NRO0" and b"GU_ZONE_ROW" in n and b"dongshu::FrontierHunterV1\0" in n
    src={p.name:p.read_text(encoding="utf8")for p in (A/"src").glob("*.rs")}
    assert not any(re.search(r"hook\(\s*offset\s*=\s*0x(?:168be8|2ee508|2f4a2c|2f22e8)",s,re.I)for s in src.values())
    before=A.parent/"compat-fhr1-r2/src/zone_audit.rs"
    assert before.read_bytes()==(A/"src/zone_audit.rs").read_bytes()
    changed=compare_manifest()
    assert len(changed)==22,changed  # 14 GMD + 7 language ARC + plugin
    gu_text=(GU/"reference/mhgu/main.elf").read_bytes()
    phoff=struct.unpack_from("<I",gu_text,28)[0]
    assert struct.unpack_from("<I",gu_text,phoff)[0]==1
    load,va=struct.unpack_from("<II",gu_text,phoff+4)
    assert va==0
    pair=gu_text[load+0xe43fc:load+0xe4404]
    assert pair.hex()=="c80ab4eecf1fa0e3" and n.count(pair)==1
    example=int(3*math.sqrt(60+50+30-100))
    full=int(3*math.sqrt(100))
    assert (example,full)==(18,30)
    metadata={
       "affinity_readback":{"native_capture":"GU E3FF8/s16 before cap at E43FC",
          "replayed_native_instructions":pair.hex(), "math_only_excess_40_and_100":[example,full],
          "scope":"native clamp unchanged; arithmetic examples, no game execution"},
       "nro_sha256":digest(PLUGIN),"changed_paths":changed,
       "all_paths":len(list(p for p in OUT.rglob("*") if p.is_file())),
       "unchanged_native_skill_trees_and_jewels":True,"seven_languages_verified":True,
       "fhr1_consumer_and_r2_zone_audit_retained":True,
       "pc":"ARM32 build and static overlay readback only; no client load",
       "switch":"same NRO/RomFS expected; not installed or hand-tested"}
    (A/"dist/readback-a.json").write_text(json.dumps(metadata,ensure_ascii=False,indent=2)+"\n",encoding="utf8")
    print(json.dumps(metadata,ensure_ascii=False,indent=2))
