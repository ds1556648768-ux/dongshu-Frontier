"""Refresh only explicitly owned GE requester fields in active offline candidates."""
from pathlib import Path
from hashlib import sha256
import argparse,json
from quest_requester import changes_from_tree

ROOT=Path(__file__).resolve().parents[1]
JOBS={
 "unknown-23605/dist/15-unknown-23605":[11023605],
 "mi-ru/dist/16-mi-ru":[11055531],
 "elzelion/dist/normal-current/gu_elzelion_normal_r31_private":[12036260],
 "elzelion/dist/extreme-current/gu_elzelion_extreme_r32_private":[12355830,12357140],
 "ice-fatalis/offline-candidates/ordinary":[11900132],
 "odibatorasu/build/odibatorasu-local-desert":[11023402],
 "odibatorasu/build/odibatorasu-local-dev":[11023402],
 "shantien/staging/local-counter-11023585":[11023585],
}
RECEIPTS={
 "elzelion/dist/normal-current/gu_elzelion_normal_r31_private":"manifest.json",
 "elzelion/dist/extreme-current/gu_elzelion_extreme_r32_private":"manifest.json",
 "shantien/staging/local-counter-11023585":"static-readback.json",
}

def digest(b): return sha256(b).hexdigest()

def plan(selected):
 changes={}
 summary={}
 for key,ids in JOBS.items():
    if selected and key not in selected:
        continue
    dest=ROOT/key
    nx=dest/"romfs/nativeNX"
    receipt_file=dest/RECEIPTS[key] if key in RECEIPTS else None
    receipt=json.loads(receipt_file.read_bytes()) if receipt_file else None
    any_updates=False
    for q in ids:
        rows,before=changes_from_tree(nx,q)
        summary[f"{key} #{q}"]={"requester_before":before,"files_changed":len(rows)}
        for rel,payload in rows.items():
            path=nx/rel
            old=path.read_bytes()
            if receipt and "files" in receipt:
                if receipt["files"].get(rel)!=digest(old):
                    raise ValueError(f"stale manifest {key}: {rel}")
                receipt["files"][rel]=digest(payload)
            if receipt and "ARC_SHA256" in receipt and rel.endswith(f"q{q}.arc"):
                if receipt["ARC_SHA256"]!=digest(old):
                    raise ValueError(f"stale ARC receipt {key}: {rel}")
                receipt["ARC_SHA256"]=digest(payload)
            any_updates=True
            changes[path]=(old,payload)
    if any_updates and receipt_file:
        changes[receipt_file]=(receipt_file.read_bytes(),(json.dumps(receipt,ensure_ascii=False,indent=2)+"\n").encode("utf8"))
 return changes,summary

def main():
 p=argparse.ArgumentParser()
 p.add_argument("--apply",action="store_true")
 p.add_argument("--backup",type=Path)
 p.add_argument("--candidate",choices=list(JOBS),action="append",help="limit current-package rewrite to these explicit candidates")
 args=p.parse_args()
 changes,summary=plan(args.candidate)
 print(json.dumps(summary,ensure_ascii=False,indent=2))
 print("total files",len(changes))
 if not args.apply: return
 if args.backup is None: raise ValueError("must preserve originals in an explicit backup directory")
 backup=args.backup.resolve()
 if not backup.is_relative_to(ROOT/"GU共享开发包") or backup.exists():
    raise ValueError("backup must be a new directory in shared package")
 for path,(old,new) in changes.items():
    if path.read_bytes()!=old: raise ValueError(f"concurrent change {path}")
    b=backup/path.relative_to(ROOT)
    b.parent.mkdir(parents=True,exist_ok=True)
    b.write_bytes(old)
 for path,(old,new) in changes.items():
    if path.read_bytes()!=old: raise ValueError(f"concurrent change {path}")
    tmp=path.with_suffix(path.suffix+".requester-tmp")
    with tmp.open("xb") as f: f.write(new)
    tmp.replace(path)
    if path.read_bytes()!=new: raise ValueError(f"readback differs {path}")
 (backup/"readback.json").write_text(json.dumps({str(k.relative_to(ROOT)):{"before":digest(a),"after":digest(b)} for k,(a,b) in changes.items()},ensure_ascii=False,indent=2)+"\n",encoding="utf8")
 reopened,_=plan(args.candidate)
 if reopened:raise ValueError("published candidates are not idempotent")

if __name__=="__main__":main()

