"""Read an SDT ledger and final port mappings. Emit only confirmed native HDE routes."""
import argparse
import json
import struct
from pathlib import Path

def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))

CATALOG = Path(__file__).resolve().with_name('status-catalog.json')

def read_catalog():
    book = read(CATALOG)
    if book.get('schema') != 1:
        raise ValueError('unsupported Frontier status catalog schema')
    entries, masks, ids, keys = {}, {}, set(), set()
    for row in book['entries']:
        entry = row['id']
        if entry in ids or row['port'] not in book['coverage'] or not row['evidence']:
            raise ValueError(f'invalid catalog row {entry}')
        ids.add(entry)
        for field, path in (('key', 'FHL1'), ('effect_key', 'FHE1')):
            tag = row.get(field)
            if tag is None:
                continue
            if (tag in keys or len(tag)!=4 or not tag.isascii() or not tag.isalnum()
                or row.get('rule_path')!=path or (field=='key' and not row['source_masks'])):
                raise ValueError(f'invalid {path} key {tag}')
            keys.add(tag)
            if field=='key':
                entries[tag] = row
        for raw in row['source_masks']:
            mask = int(raw, 0)
            if not 0 < mask <= 0xffffffff:
                raise ValueError(f'invalid original mask: {raw}')
            if not row.get('shared_source_mask'):
                if mask in masks:
                    raise ValueError(f'duplicate exclusive original mask: {raw}')
                masks[mask] = row
        for proof in row['evidence']:
            if proof.endswith(('.md','.json','.toml')) and not (CATALOG.parent / proof).is_file():
                raise ValueError(f'missing evidence: {proof}')
    return book, entries, masks

def validate_effects(effects):
    book, by_key, by_mask = read_catalog()
    direct_only = {row['effect_key'] for row in book['entries'] if 'effect_key' in row}
    reserved = {mask: row for mask,row in by_mask.items() if row['key'] is None}
    for mask, tag in effects.items():
        if tag in direct_only:
            raise ValueError(f'{tag}: use the FHE1 driver for this effect')
        for bit, row in reserved.items():
            if mask & bit:
                raise ValueError(f'{mask:#x}: {row["id"]} has no independent FHL1 route')
        entry = by_mask.get(mask)
        if entry is not None and entry['key'] != tag:
            expected = entry['key'] or 'not yet supported'
            raise ValueError(f'{mask:#x}: {entry["id"]} requires {expected}, not {tag}')
        if tag in by_key and mask not in (int(m,0) for m in by_key[tag]['source_masks']):
            raise ValueError(f'{tag}: no exact source mask evidence for {mask:#x}')

def sdt_contracts(book):
    for entry in book["entries"]:
        source = entry.get("source")
        if isinstance(source, dict) and "aux_family" in source:
            yield entry["id"], source
        if entry["id"] == "zenith_thunder_xl" and "collapse" in source:
            yield "zenith_thunder_collapse", source["collapse"]
        if entry["id"] == "zenith_fire_xl":
            for row in source["cadence"]:
                yield f"zenith_fire_cadence_{row['aux_row']}", row
        if entry["id"] == "zenith_venom":
            yield "zenith_venom_ward", source["ward"]
            for row in source["tier_rows"]:
                yield f"zenith_venom_tier_{row['tier']}", dict(
                    aux_family=source["sdt_parameter_family"], aux_row=row["entry"], raw=row["raw"])


def read_sdt_settings(path, book):
    sdt = path.read_bytes()
    headers = {}
    for offset in range(0, len(sdt) - 27, 28):
        variant, family = struct.unpack_from("<HH", sdt, offset)
        if family >= 0x8000:
            break
        table, count = struct.unpack_from("<II", sdt, offset + 20)
        if variant == 0:
            headers[family] = (offset, table, count)
    records = []
    for name, source in sdt_contracts(book):
        family, index = source["aux_family"], source["aux_row"]
        header, table, count = headers[family]
        offset = table + index * 32
        raw = sdt[offset:offset + 32]
        if not table or not 0 <= index < count or raw != bytes.fromhex(source["raw"]):
            raise ValueError(f"{name}: SDT settings differ from catalog")
        records.append(dict(status=name, family=family, row=index, header=hex(header),
                            table=hex(table), offset=hex(offset), raw=raw.hex()))
    for entry in book["entries"]:
        source = entry.get("source", {})
        if not isinstance(source, dict) or "hit_family" not in source:
            continue
        family = source["hit_family"]
        header = headers[family][0]
        hit_count, _, table = struct.unpack_from("<HHI", sdt, header + 4)
        for item in source["hits"]:
            row = item["row"]
            offset = table + 40 * row
            hit = sdt[offset:offset + 40]
            if not table or not 0 <= row < hit_count or hit.hex() != item["raw"]:
                raise ValueError(f'{entry["id"]}: SDT contact row {row} differs from catalog')
            records.append(dict(status=entry["id"], family=family, row=row, header=hex(header),
                                table=hex(table), offset=hex(offset), raw=hit.hex(),
                                reaction=struct.unpack_from("<H",hit,6)[0],
                                source_mask=hex(struct.unpack_from("<I",hit,20)[0])))
    magnetism = next(entry["source"] for entry in book["entries"] if entry["id"] == "magnetism")
    field = magnetism.get("field")
    if field:
        header = headers[field["family"]][0]
        _, shape_count, hit_table = struct.unpack_from("<HHI", sdt, header + 4)
        shape_table, = struct.unpack_from("<I", sdt, header + 16)
        for row in field["discrete_rows"]:
            shape_index, = struct.unpack_from("<H", sdt, hit_table + 40 * row + 16)
            pointers = struct.unpack_from("<8I", sdt, shape_table + 32 * shape_index)
            shape_rows = []
            for pointer in dict.fromkeys(pointers):
                joint, kind, _, _, radius, *_ = struct.unpack_from("<HHI8f", sdt, pointer)
                terminator, = struct.unpack_from("<H", sdt, pointer + 40)
                if (shape_index >= shape_count or not pointer or kind != 0 or terminator != 0xffff
                        or (joint, radius) != (field["discrete_shape_joint"], field["discrete_shape_radius"])):
                    raise ValueError("magnetic discrete pulse shape differs")
                shape_rows.append(dict(pointer=hex(pointer), joint=joint, radius=radius))
            records.append(dict(status="magnetism_discrete_shape", row=row, family=field["family"],
                                shape_index=shape_index, members=shape_rows))
    blast = next(entry["source"] for entry in book["entries"] if entry["id"] == "enhanced_blast")
    wave = blast.get("wave")
    if wave:
        header = headers[wave["family"]][0]
        hit_count, shape_count, hit_table = struct.unpack_from("<HHI", sdt, header + 4)
        shape_table, = struct.unpack_from("<I", sdt, header + 16)
        hit_offset = hit_table + 40 * wave["row"]
        hit = sdt[hit_offset:hit_offset + 40]
        shape_index, = struct.unpack_from("<H", hit, 16)
        shape_entry = shape_table + 32 * shape_index
        pointers = struct.unpack_from("<8I", sdt, shape_entry)
        first = pointers[0]
        shape = sdt[first:first + 40]
        terminator, = struct.unpack_from("<H", sdt, first + 40)
        delay, lifetime = struct.unpack_from("<HH", hit)
        radius, = struct.unpack_from("<f", shape, 12)
        if not (wave["row"] < hit_count and shape_index < shape_count
                and shape_index == wave["shape"] and wave["shape_record_stride"] == 32
                and first and all(pointer == first for pointer in pointers)
                and terminator == 0xffff and hit.hex() == wave["hit_raw"]
                and shape.hex() == wave["shape_raw"]
                and (delay >> 1, lifetime >> 1, radius) ==
                    (wave["delay_source_steps"], wave["duration_source_steps"], wave["radius_source"])):
            raise ValueError("EBLS source wave differs from catalog")
        records.append(dict(status="enhanced_blast_wave", family=wave["family"], row=wave["row"],
                            header=hex(header), offset=hex(hit_offset), raw=hit.hex(),
                            shape=shape_index, shape_record=hex(shape_entry), shape_pointers=list(map(hex,pointers)),
                            shape_raw=shape.hex(), shape_count=1, radius_source=radius,
                            delay_source_steps=delay >> 1, duration_source_steps=lifetime >> 1))
    return records


def absolute_freeze_skill(book):
    effect = next(entry for entry in book["entries"] if entry["id"] == "absolute_freeze")
    return effect["source"]["skill"]


def absolute_freeze_steps(raw, settings):
    if len(raw) != settings["stride"] or len(raw) != 68 or struct.unpack_from("<I", raw)[0] != 3:
        raise ValueError("invalid absolute freeze protection skill record")
    return [settings["unprotected_steps"], *struct.unpack_from("<3I", raw, 36)]


def read_dat_absolute_freeze(path, book):
    settings = absolute_freeze_skill(book)
    with path.open("rb") as handle:
        handle.seek(settings["pointer"])
        table, = struct.unpack("<I", handle.read(4))
        offset = table + settings["stride"] * settings["row"]
        if offset + settings["stride"] > path.stat().st_size:
            raise ValueError("expected readable mhfdat skill table")
        handle.seek(offset)
        raw = handle.read(settings["stride"])
    if raw.hex() != settings["raw"]:
        raise ValueError("absolute freeze protection differs from catalog")
    return dict(skill_row=settings["row"], pointer=hex(settings["pointer"]), table=hex(table),
                offset=hex(offset), raw=raw.hex(), duration_by_tier=absolute_freeze_steps(raw, settings))


def read_mag_item(path, codepage, book):
    entry = next(r for r in book["entries"] if r["id"] == "magnetism")["source"]["cure_item"]
    data = path.read_bytes()
    def word(at): return struct.unpack_from("<I",data,at)[0]
    item = entry["source_id"]
    names, rows, meta = word(0x100), word(0xfc), word(0x10)
    count, = struct.unpack_from("<H",data,meta+8)
    if not item < count:
        raise ValueError("missing original magnetism medicine")
    offset = rows + 36 * item
    raw = data[offset:offset+36]
    name_ptr = word(names + 4 * item)
    name = data[name_ptr:data.index(b"\0",name_ptr)].decode(codepage)
    carry, sell = raw[3], word(offset+16)
    if (carry,sell) != (entry["source_carry"],entry["source_sell"]):
        raise ValueError("original magnetism medicine identity differs")
    return dict(source_id=item, gu_custom_id=entry["gu_custom_id"], name=name,
                name_ptr=hex(name_ptr), offset=hex(offset), source_carry=carry,
                source_sell=sell, raw=raw.hex())


def rust_contract():
    book, by_key, by_mask = read_catalog()
    lines = [
        '// Generated from status-catalog.json by state_rules.py --rust-contract.',
        '// Only affects the independent FHS1/FHL1 state routes.',
        'pub(super) fn permits(effect:u32,mask:u32,protected:bool)->bool {',
        '    match effect {',
    ]
    for tag, row in by_key.items():
        exact = '|'.join(hex(int(m,0)) for m in row['source_masks'])
        lines.append(f'        k if k==u32::from_le_bytes(*b"{tag}")=>protected && matches!(mask,{exact}),')
    for row in book['entries']:
        tag = row.get('effect_key')
        if tag is not None:
            lines.append(f'        k if k==u32::from_le_bytes(*b"{tag}")=>false,')
    reserved = '|'.join(hex(m) for m,row in by_mask.items() if row['key'] is None)
    if reserved:
        lines.append(f'        _=>mask&({reserved})==0,')
    else:
        lines.append('        _=>true,')
    lines += ['    }','}']
    absolute = absolute_freeze_skill(book)
    steps = absolute_freeze_steps(bytes.fromhex(absolute["raw"]), absolute)
    lines.append(f'pub(crate) const ABSOLUTE_FREEZE_STEPS:[u16;4]={steps};')
    zenith = by_key.get("ZNTP")
    if zenith:
        source = zenith["source"]
        rows = source["tier_rows"]
        if [q["tier"] for q in rows] != [0,1,2,3]:
            raise ValueError("missing original Zenith tiers")
        for q in rows:
            raw = bytes.fromhex(q["raw"])
            if (len(raw)!=32 or struct.unpack_from("<I",raw,20)[0]!=q["interval"]
                or struct.unpack_from("<I",raw,24)[0]!=q["damage"]):
                raise ValueError("changed original Zenith DOT row")
        lines += [
            f'pub(crate) const ZENITH_DOSES:i16={source["dose_increase"]};',
            f'pub(crate) const ZENITH_RESIST_PERIOD:u16={source["protection_period_multiplier"]};',
            f'pub(crate) const ZENITH_RESIST_DAMAGE:u16={source["protection_damage_divisor"]};',
            'pub(crate) const ZENITH_TIERS:[(u16,u16);4]=['
               +','.join(f'({q["interval"]},{q["damage"]})' for q in rows)+'];',
        ]
    dark = next((x for x in book["entries"] if x["id"]=="darkness"),None)
    if dark is not None:
        for i,q in enumerate(dark["layers"],1):
            row=bytes.fromhex(q["raw"])
            if len(row)!=32 or q["index"]!=i or struct.unpack_from("<fIII",row,12)!=(q["max_alpha"],q["asset_group"],q["mesh"],q["ramp_steps"]):
                raise ValueError("changed original darkness layer data")
        lines.append('pub(crate) const DARK_LAYERS:[(u32,u32);2]=['+
            ','.join(f'({q["max_alpha"]},{q["ramp_steps"]})' for q in dark["layers"])+'];')
    for name, source in sdt_contracts(book):
        row = bytes.fromhex(source["raw"])
        if len(row) != 32:
            raise ValueError(f"{name}: invalid setting row size")
        if name == "enhanced_blast":
            seconds, budget, natural, contact = struct.unpack_from("<4i", row, 16)
            if (source["aux_family"], source["aux_row"]) != (172, 0) or (
                seconds * 30, budget, natural, contact
            ) != tuple(source[key] for key in (
                "duration_steps", "evasion_budget", "natural_damage", "contact_damage"
            )):
                raise ValueError("changed original enhanced blast row")
            lines.extend([
                f"pub(crate) const BLAST_DURATION:u16={seconds * 30};",
                f"pub(crate) const BLAST_EVASION_BUDGET:u8={budget};",
                f"pub(crate) const BLAST_NATURAL_DAMAGE:u16={natural};",
                f"pub(crate) const BLAST_CONTACT_DAMAGE:u16={contact};",
            ])
            continue
        if name == "zenith_venom_ward":
            duration, = struct.unpack_from("<I", row, 24)
            if (source["aux_family"], source["aux_row"], duration) != (999, 31, source["duration_steps"]):
                raise ValueError("changed original Zenith venom ward row")
            lines.append(f"pub(crate) const ZENITH_WARD_DURATION:u16={duration};")
            continue
        if name.startswith("zenith_venom_tier_"):
            continue
        if name.startswith("zenith_fire_cadence_"):
            period, damage = struct.unpack_from("<II", row, 16)
            if (period, damage) != (source["period"], source["damage"]):
                raise ValueError("changed original Zenith fire cadence row")
            if source["aux_row"] == 93:
                fire = next(entry["source"] for entry in book["entries"] if entry["id"] == "zenith_fire_xl")
                cadence = fire["cadence"]
                if [item["aux_row"] for item in cadence] != list(range(93, 97)):
                    raise ValueError("missing original Zenith fire cadence row")
                table = ",".join(f"({item['period']},{item['damage']})" for item in cadence)
                lines.append(f"pub(crate) const FIRE_CADENCE:[(u16,i16);4]=[{table}];")
            continue
        if name == "zenith_thunder_collapse":
            cadence, loss = struct.unpack_from("<2I", row, 16)
            if (source["aux_family"], source["aux_row"], cadence, loss) != (
                315, 0, source["duration_cadence_original"], source["cap_loss_original"]
            ):
                raise ValueError("changed original heart collapse row")
            continue
        names = ("fire", "water", "ice", "thunder", "dragon")
        kind = name.removeprefix("zenith_").removesuffix("_xl")
        resistance, effect_parameter, recovery_factor, _, duration = struct.unpack_from("<4fI", row)
        if source["aux_family"] != 999 or source["aux_row"] != 19 + names.index(kind) or (
            resistance != source["resist_threshold"] or duration != source["duration_steps"]
        ):
            raise ValueError(f"{name}: changed original element row")
        lines.extend([
            f"pub(crate) const {kind.upper()}_DURATION:u16={duration};",
            f"pub(crate) const {kind.upper()}_RESISTANCE:i32={int(resistance)};",
        ])
        if kind == "water" and recovery_factor != 0.125:
            raise ValueError("changed original Zenith water recovery factor")
        if kind == "fire":
            floor, = struct.unpack_from("<i", row, 28)
            lines.append(f"pub(crate) const FIRE_CAP_FLOOR:i16={floor};")
        if kind in ("ice", "thunder"):
            period, delta, final = struct.unpack_from("<3I", row, 20)
            expected = (source["passive_period"], source["passive_source_cost"], source["guard_steps"]) if kind == "ice" else (0,0,0)
            if (period, delta, final) != expected:
                raise ValueError(f"{name}: changed original erosion fields")
            if kind == "ice":
                lines += [f"pub(crate) const ICE_DRAIN_PERIOD:u16={period};",
                          f"pub(crate) const ICE_DRAIN_GU:f32={float(delta*2)};",
                          f"pub(crate) const ICE_POST_THAW_GUARD:u16={final};"]
        if kind == "dragon":
            lines.append(f"pub(crate) const DRAGON_SPECIAL_HP:u16={int(-effect_parameter)};")
    sleep = next((x for x in book["entries"] if x["id"]=="zenith_heavy_sleep"),None)
    if sleep and sleep.get('source'):
        emd=sleep["source"]["sleep_time"]
        row=bytes.fromhex(emd['raw'])
        if (len(row)!=40 or emd['species']!=74 or emd['row']!=199 or
            struct.unpack_from("<HH",row,32)!=(emd['doze'],emd['sleep'])):
            raise ValueError("changed original Zenith sleep EMD time")
        lines.append(f'pub(crate) const HEAVY_SLEEP_DURATION:u16={emd["sleep"]};')
    return '\n'.join(lines+[''])

def compile_rules(profile):
    cfg = read(profile)
    root = profile.parent
    ledger = read(root / cfg['ledger'])
    mapping = read(root / cfg['mapping'])
    routes = mapping.get('routes')
    if routes is None:
        routes = [dict(source=int(k), row=v['gu_row'], kind='body')
                  for k,v in mapping['body_row_mapping'].items()]
    kinds = {'body':'BODY', 'ground':'GROUND', 'projectile':'PROJECTILE'}
    by_source = {}
    seen = set()
    for link in routes:
        row = link['row']
        if type(row) is not int or not 0 <= row <= 65535 or row in seen:
            raise ValueError(f'ambiguous or invalid HDE row {row}')
        seen.add(row)
        if link['kind'] not in kinds:
            raise ValueError(link)
        by_source.setdefault(link['source'], []).append(link)
    effects = {int(k,0):v for k,v in cfg['effects'].items()}
    for mask,tag in effects.items():
        if not 0 < mask <= 0xffffffff or not (len(tag)==4 and tag.isascii() and tag.isalnum()):
            raise ValueError((mask,tag))
    validate_effects(effects)
    rows = {}
    for r in ledger['attack_rows']:
        n = r['row']
        if type(n) is not int or not 0 <= n <= 65535 or n in rows:
            raise ValueError(f'invalid source row {n}')
        raw = bytes.fromhex(r['raw'])
        if len(raw)!=40 or struct.unpack_from('<I',raw,20)[0]!=r['status_mask']:
            raise ValueError(f'SDT mask mismatch at {n}')
        rows[n] = r
    if by_source.keys()-rows.keys():
        raise ValueError('mapping references missing SDT rows')
    out = ['// Generated from source evidence and final GU mapping.', 'pub const RULES:&[crate::fhr::Rule]=&[']
    missing,unresolved = [],{}
    for n,r in rows.items():
        mask = r['status_mask']
        if not mask:
            continue
        if mask not in effects:
            unresolved.setdefault(hex(mask),[]).append(n)
            continue
        if n not in by_source:
            missing.append(n)
            continue
        for link in by_source[n]:
            out.append('    crate::fhr::Rule{row:%d,source:%d,kind:crate::fhr::%s,effect:u32::from_le_bytes(*b"%s"),mask:%#x},'
                       % (link['row'],n,kinds[link['kind']],effects[mask],mask))
    print('HDE rules',len(out)-2,'missing HDE',missing,'unclassified',unresolved)
    if 'reference' in cfg:
        ref = read(root / cfg['reference'])
        row = rows[ref['row']]
        src = (root / cfg['sdt']).read_bytes()
        family = ledger['family_pointer']
        table = struct.unpack_from('<I',src,family+8)[0]
        at = table + 40*row['row']
        if at != row['pointer'] or src[at:at+40] != bytes.fromhex(row['raw']):
            raise ValueError('reference SDT differs from ledger')
        mask = row['status_mask']
        if ref['native_status']!=cfg['expected_status'] or mask!=int(cfg['expected_mask'],0):
            raise ValueError('reference status or mask mismatch')
        print('SDT',row['row'],'mask',hex(mask),'source status',ref['native_status'],
              'effect',effects[mask],'routes',by_source.get(row['row'],[]))
    return '\n'.join(out+ ['];',''])

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    mode=p.add_mutually_exclusive_group(required=True)
    mode.add_argument('profile',type=Path,nargs='?')
    mode.add_argument('--catalog',action='store_true')
    mode.add_argument('--sdt-source',type=Path,help='verify source settings against a readable decoded mhfsdt.bin')
    mode.add_argument('--dat-source',type=Path,help='verify absolute freeze skill against readable mhfdat')
    mode.add_argument('--magnetism-item',type=Path,help='read red blood from an existing plain mhfdat')
    mode.add_argument('--rust-contract',type=Path)
    p.add_argument('--out',type=Path)
    p.add_argument('--item-codepage',choices=('cp932','cp950'),default='cp950')
    args=p.parse_args()
    if args.catalog:
        print(json.dumps(read_catalog()[0],ensure_ascii=False,indent=2))
    elif args.sdt_source:
        report = json.dumps(read_sdt_settings(args.sdt_source, read_catalog()[0]), ensure_ascii=False, indent=2)
        if args.out:
            args.out.write_text(report + '\n', encoding='utf8')
        else:
            print(report)
    elif args.dat_source:
        report = json.dumps(read_dat_absolute_freeze(args.dat_source, read_catalog()[0]), ensure_ascii=False, indent=2)
        if args.out:
            args.out.write_text(report + '\n', encoding='utf8')
        else:
            print(report)
    elif args.magnetism_item:
        print(json.dumps(read_mag_item(args.magnetism_item,args.item_codepage,read_catalog()[0]),
                         ensure_ascii=False,indent=2))
    elif args.rust_contract:
        args.rust_contract.write_text(rust_contract(),encoding='utf8')
    elif args.profile:
        rules=compile_rules(args.profile)
        if args.out:
            args.out.write_text(rules,encoding='utf8')
