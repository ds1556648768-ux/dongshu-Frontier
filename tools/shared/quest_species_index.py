
import argparse
import json
import re
import sys
from time import perf_counter
from pathlib import Path
parser = argparse.ArgumentParser(description="Index one species in an existing clear quest directory.")
parser.add_argument("frontier", type=Path)
parser.add_argument("species", type=int)
parser.add_argument("--quests", type=Path)
parser.add_argument("--id", type=int, action="append", help="read only this quest ID (repeatable)")
parser.add_argument("--json", action="store_true", help="emit grouped records and validate the six sources for each --id")
args = parser.parse_args()
if not 1 <= args.species <= 254:
    parser.error("species must be between 1 and 254")
if args.id and any(not 1 <= ident <= 65534 for ident in args.id):
    parser.error("quest IDs must be between 1 and 65534")
sys.path.insert(0, str(args.frontier / "equipment_workshop"))
from quest_core import Quest,read,rank_label
root = args.quests or args.frontier / "text_inspection/quest_decoded"
if not root.is_dir():
    parser.error(f"quest directory does not exist: {root}")
started = perf_counter()
total = 0
skipped = 0
matches=[]
targeted = args.json and args.id
checks = {}
if targeted:
    checks = {
        ident: {} for ident in sorted(set(args.id))
    }
    paths = [
        root / f"{ident:05d}{cycle}{season}.bin"
        for ident in checks for cycle in "dn" for season in range(3)
    ]
else:
    paths = root.glob('*.bin') if not args.id else {
        file for ident in args.id for file in root.glob(f'{ident:05d}[dn][012].bin')
    }
for file in sorted(paths):
    if not re.fullmatch(r'\d{5}[dn][012]\.bin', file.name):
        continue
    if targeted:
        expected_id = int(file.name[:5])
        source_check = {}
        checks[expected_id][file.name] = source_check
        if not file.is_file():
            source_check["status"] = "missing_file"
            continue
    total += 1
    try:
        b = file.read_bytes()
        if not targeted:
            block = read(b, 24)
            ptr = read(b, block + 12) if block else 0
            if not ptr or args.species not in b[ptr:ptr+300:60].split(b'\xff')[0]:
                continue
        q = Quest(b)
    except (ValueError, IndexError, OSError) as exc:
        if isinstance(exc, OSError) and not targeted:
            raise
        skipped += 1
        if targeted:
            source_check.update(status="parse_skip", detail=str(exc))
        continue
    if targeted:
        if q.fields["id"] != expected_id:
            source_check.update(status="id_mismatch", actual_id=q.fields["id"])
            continue
        if not any(row[0] == args.species for row in q.monsters):
            source_check.update(status="species_mismatch", species=[row[0] for row in q.monsters])
            continue
        source_check.update(status="matched", form=b[q.main + 0x91])
    m=q.main
    spawn_witness = [
        dict(record_offset=hex(offset), logical_room=row[1], physical_stage=row[2],
             yaw_raw=row[3], position=row[4:7])
        for offset, row in zip(q.monster_offsets, q.monsters) if row[0] == args.species
    ]
    matches.append(dict(spawn_witness=spawn_witness, form_offset=hex(m + 0x91), id=q.fields['id'],title=' '.join(q.texts[0].split()),difficulty=rank_label(q.texts[0],read(b,m+8,'H')),form=b[m+0x91],flags=[b[m+x] for x in (0x97,0x99)],stat=q.general['stat_table'],map=q.map_id,spawn=[r[1:4] for r in q.monsters if r[0]==args.species],source=str(file), objectives=q.objectives, time_frames=q.fields['time_frames']))

groups={}
for r in matches:
    f=Path(r.pop('source')).name
    key=json.dumps(r,ensure_ascii=False)
    groups.setdefault(key,[]).append(f)
if args.json:
    records = [dict(json.loads(key), sources=names) for key, names in groups.items()]
    result = dict(species=args.species, files=total, matched=len(matches),
                  parse_skips=skipped, records=records)
    if targeted:
        validation = []
        for ident, sources in checks.items():
            forms = {check["form"] for check in sources.values() if check["status"] == "matched"}
            complete = all(check["status"] == "matched" for check in sources.values())
            conflict = len(forms) > 1
            validation.append(dict(id=ident, complete=complete, form_conflict=conflict,
                                   passed=complete and not conflict, sources=sources))
        result["validation"] = validation
    print(json.dumps(result, ensure_ascii=False, indent=2))
else:
    for key, names in groups.items():
        print(key, ','.join(sorted(names)))

print(f"files={total} matched={len(matches)} parse_skips={skipped} elapsed_seconds={perf_counter()-started:.2f}", file=sys.stderr)



if targeted and not all(check["passed"] for check in validation):
    sys.exit(1)
