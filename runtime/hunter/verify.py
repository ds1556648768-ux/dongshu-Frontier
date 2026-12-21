"""Read back candidate NROs and hook ownership. This does not test GU behavior."""
from pathlib import Path
import re
from collections import Counter
base=Path(__file__).resolve().parent
hooks=['168be8','2ee508','2f4a2c','2f22e8']
def read_absolute_freeze_archive(arc, runtime):
    """Read every native GU ARC member and its compiled seven-route PEL table."""
    import hashlib
    import struct
    import zlib

    routes = (base / "assets/absolute_freeze_fx.routes.bin").read_bytes()
    if len(routes) != 28 or routes not in runtime:
        raise ValueError("compiled absolute freeze particle routes missing")
    fragments = list(struct.iter_unpack("<HH", routes))
    expected = [(0,4), (4,2), (6,6), (12,5), (17,4), (21,2), (23,13)]
    if fragments != expected or arc[:8] != b"ARC\0\x11\0\x4b\0":
        raise ValueError("absolute freeze ARC or particle route layout differs")
    entries = {}
    for i in range(75):
        at = 12 + 80 * i
        name = arc[at:at+64].split(b"\0", 1)[0]
        kind, size, info, offset = struct.unpack_from("<4I", arc, at+64)
        key = (name,kind)
        if not name.startswith(br"effect\fz_absice" + b"\\") or key in entries:
            raise ValueError("wrong or duplicate absolute freeze member")
        if not size or not 6012 <= offset <= len(arc)-size:
            raise ValueError("invalid absolute freeze member span")
        raw = zlib.decompress(arc[offset:offset+size])
        if len(raw) != info & 0x1fffffff:
            raise ValueError("invalid decompressed absolute freeze member size")
        entries[key] = raw
    path = br"effect\fz_absice\particles"
    pel = entries.get((path,0x5a525c16), b"")
    if (pel[:4] != b"PEL\0" or struct.unpack_from("<I",pel,12)[0] != 36
        or sum(kind == 0x6d5ae854 for _,kind in entries) != 36 or path not in runtime
        or br"arc\dongshu\absolute_freeze_fx" not in runtime):
        raise ValueError("absolute freeze PEL effects or native path missing")
    return {"members":len(entries),"bytes":len(arc),"sha256":hashlib.sha256(arc).hexdigest(),
            "routes":fragments,"member":path.decode(),
            "route_sha256":hashlib.sha256(routes).hexdigest()}


MAGNETISM_ARCHIVES = {
    "rukodiora": (47, "r", [(0, 7), (7, 9), (16, 4), (20, 1)]),
    "leviore": (34, "l", [(0, 9), (9, 4), (13, 1)]),
    "gougarf": (16, "g", [(0, 4), (4, 1)]),
    "sound": (3, "s", []),
    "type19": (7, "p", [(0, 3)]),
}


def read_magnetic_archive(arc, runtime, flavor):
    import hashlib
    import struct
    import zlib

    count, suffix, routes = MAGNETISM_ARCHIVES[flavor]
    compiled_count = struct.unpack_from("<H", arc, 6)[0]
    if flavor == "type19" and compiled_count == 73:
        count = 73
        routes = [(index, 1) for index in range(69)]
    if arc[:6] != b"ARC\0\x11\0" or struct.unpack_from("<H", arc, 6)[0] != count:
        raise ValueError(f"invalid magnetic ARC header: {flavor}")
    archive = f"arc\\dongshu\\magnetism_{flavor}".encode()
    path = (br"sound\se\fz_magn_s\mark" if flavor == "sound"
            else fr"effect\fz_magn_{suffix}\particles".encode())
    if archive not in runtime or path not in runtime:
        raise ValueError(f"runtime magnetic ARC or member route missing: {flavor}")

    entries = {}
    data_start = 12 + 80 * count
    namespace = path.rsplit(b"\\", 1)[0]
    for i in range(count):
        at = 12 + 80 * i
        name = arc[at:at+64].split(b"\0", 1)[0]
        kind, size, flags, offset = struct.unpack_from("<4I", arc, at+64)
        if (name, kind) in entries or not name.startswith(namespace + b"\\"):
            raise ValueError(f"unexpected magnetic member: {name!r}")
        if not size or not data_start <= offset <= len(arc) - size:
            raise ValueError(f"invalid magnetic ARC member span: {name!r}")
        raw = zlib.decompress(arc[offset:offset+size])
        if len(raw) != (flags & 0x1fffffff):
            raise ValueError(f"invalid magnetic ARC member size: {name!r}")
        entries[name, kind] = raw
    if flavor == "sound":
        srqr = entries[path, 0x1bcc4966]
        if srqr[:4] != b"SRQR" or entries[path, 0x15d782fb][:4] != b"SBKR" or not any(
                kind == 0x79c47b59 for _, kind in entries):
            raise ValueError("original magnetic queue or waveform is missing")
    else:
        compiled = b"".join(struct.pack("<HH", *row) for row in routes)
        pel = entries[path, 0x5a525c16]
        if (compiled not in runtime or list(struct.iter_unpack("<HH", compiled)) != routes
                or pel[:4] != b"PEL\0" or struct.unpack_from("<I", pel, 12)[0] != sum(length for _, length in routes)):
            raise ValueError(f"magnetic PEL and compiled route table differ: {flavor}")
    return {"members": count, "sha256": hashlib.sha256(arc).hexdigest(), "bytes": len(arc),
            "routes": [list(route) for route in routes], "member": path.decode()}


def read_type19_motion(runtime):
    import hashlib
    import struct

    raw = (base / "assets/magnetism_type19.motion.bin").read_bytes()
    if len(raw) != 321 or raw not in runtime:
        raise ValueError("compiled type19 travel and lighting table missing")
    if b"dongshu::FrontierMagneticMapAppearanceV1\0" not in runtime:
        raise ValueError("compiled original lighting input missing")
    samples = [(i, raw[i]) for i in (0, 1, 2, 65, 66, 128, 129, 139, 140)]
    if samples != [(0,0),(1,1),(2,2),(65,11),(66,8),(128,1),(129,4),(139,21),(140,22)]:
        raise ValueError("original palette samples differ")
    offset = 141
    motions = []
    checked = [(48, (0,-400.0,-20.0,-200.0), (48,-50.0,200.0,-100.0)),
               (43, (0,0.0,0.0,0.0), (43,0.0,460.0,0.0)),
               (52, (0,400.0,-20.0,200.0), (52,50.0,200.0,100.0))]
    for expected in checked:
        life, count = struct.unpack_from("<HH", raw, offset)
        offset += 4
        keys = [struct.unpack_from("<Hfff", raw, offset + 14*i) for i in range(count)]
        if (life, keys[0], keys[-1]) != expected or count != 4:
            raise ValueError("original type19 travel differs")
        motions.append({"life":life,"keys":[list(key) for key in keys]})
        offset += 14 * count
    if offset != len(raw):
        raise ValueError("unused type19 travel bytes")
    # Source movement at the full, half and lower-clamped speed gains, before yaw.
    gains = [round(min(1.0, max(0.1, speed / 60.0)) * 0.5 * 1.3333, 8)
             for speed in (60, 30, 0.75)]
    assert gains == [0.66665, 0.333325, 0.066665]
    return {"motion_sha256": hashlib.sha256(raw).hexdigest(),
            "palette_samples": [list(x) for x in samples], "curves": motions,
            "speed_gains": gains, "lighting": "FMC1, neutral when original environment is unbound"}


def read_magnetic_field_source(path):
    import struct

    anchors = {
        0x81d8b408: "27f540f4002806d098f80100",
        0x81d8b42c: "0629f6d098f8a60a0028f2d0",
        0x81d8b448: "40f25240b8f82c138142e4d0",
        0x81d8b45e: "5ff40040c4f2894000ee900a",
        0x81841e6e: "49f1a4f2002801d0002000e0",
    }
    elf = path.read_bytes()
    if elf[:6] != b"\x7fELF\x01\x01" or struct.unpack_from("<H", elf, 18)[0] != 40:
        raise ValueError("expected original Vita ARM ELF")
    pht, = struct.unpack_from("<I", elf, 28)
    stride, count = struct.unpack_from("<HH", elf, 42)
    segments = [struct.unpack_from("<8I", elf, pht + i * stride) for i in range(count)]
    for address, wanted in anchors.items():
        size = len(wanted) // 2
        offset, = [offset + address - vaddr for kind, offset, vaddr, _, end, _, _, _ in segments
                   if kind == 1 and vaddr <= address and address + size <= vaddr + end]
        if elf[offset:offset+size].hex() != wanted:
            raise ValueError(f"original magnetic field anchor differs at {address:#x}")
    return {hex(address): code for address, code in anchors.items()}


def read_magnetic_tuning():
    """Compare port data and source dispatch against exact representative calculations."""
    import json
    import math

    physics = (base / "magnetism.rs").read_text(encoding="utf-8")
    runtime = (base / "magnetism_runtime.rs").read_text(encoding="utf-8")
    catalog = json.loads((base / "status-catalog.json").read_text(encoding="utf-8"))
    field = next(e for e in catalog["entries"] if e["id"] == "magnetism")["source"]["field"]
    radius, speed = (float(re.search(rf"const {name}: f32 = ([0-9.]+);", physics)[1])
                     for name in ("FIELD_RADIUS", "FIELD_PULL_DISTANCE_GU"))
    required = (
        "marked.then(|| field_source(life, position))", "else if pulse.is_none()",
        "magnetism_native::move_step(life, delta)", "source.area != area",
        "phase(source.spec.owner)",
    )
    if ((radius, speed, field["gu_pull_source_hz"]) !=
            (float(field["range_source"]), float(field["gu_pull_distance_per_source_step"]), 30)
            or any(token not in runtime for token in required)
            or "outside.min(FIELD_PULL_DISTANCE_GU) / distance" not in physics):
        raise ValueError("magnetic field tuning and real dispatcher differ")
    cases = [
        ("outside", (1200.0, 0.0), (0.0, 0.0), True, False, (-0.25, 0.0)),
        ("diagonal", (720.0, 960.0), (0.0, 0.0), True, False, (-0.15, -0.2)),
        ("shifted owner", (1250.0, 30.0), (50.0, 30.0), True, False, (-0.25, 0.0)),
        ("clamp", (1100.125, 0.0), (0.0, 0.0), True, False, (-0.125, 0.0)),
        ("edge", (1100.0, 0.0), (0.0, 0.0), True, False, None),
        ("inside", (1099.0, 0.0), (0.0, 0.0), True, False, None),
        ("source inactive or mark absent", (1200.0, 0.0), (0.0, 0.0), False, False, None),
        ("real pulse wins", (1200.0, 0.0), (0.0, 0.0), True, True, None),
    ]
    evidence = []
    for label, hunter, owner, eligible, pulse, expected in cases:
        dx, dz = (o - h for o, h in zip(owner, hunter))
        distance = math.hypot(dx, dz)
        result = None
        if eligible and not pulse and distance > radius:
            factor = min(distance - radius, speed) / distance
            result = tuple(round(x * factor, 8) for x in (dx, dz))
        if result != expected:
            raise ValueError(f"magnetic field tuning sample differs: {label}")
        evidence.append({"case": label, "hunter": list(hunter), "owner": list(owner),
                         "eligible": eligible, "real_pulse": pulse,
                         "expected": list(expected) if expected else None,
                         "calculated": list(result) if result else None})
    return {"distance_gu_per_source_step": speed, "source_hz": 30, "radius_inner": radius,
            "original_speed_verified": False, "static_samples": evidence}

def read_thunder_archive(arc, runtime):
    import hashlib
    import struct
    import zlib

    count = struct.unpack_from("<H", arc, 6)[0]
    routes = (base / "assets/zenith_thunder_fx.routes.bin").read_bytes()
    if count != 24 or arc[:6] != b"ARC\0\x11\0" or routes != bytes([0,0,9,0]) or routes not in runtime:
        raise ValueError("invalid original Thunder XL ARC or route bytes")
    paths = (br"effect\fz_zthr\particles", br"sound\se\fz_zthr\thunder")
    if any(k not in runtime for k in (*paths, br"arc\dongshu\zenith_thunder_fx", b"ZTHR")):
        raise ValueError("Thunder XL presentation or application missing from runtime")
    assets = {}
    for index in range(count):
        at = 12 + 80*index
        name = arc[at:at+64].split(b"\0",1)[0]
        kind,size,flags,pos = struct.unpack_from("<4I",arc,at+64)
        if ((name,kind) in assets or not size or not 12+80*count <= pos <= len(arc)-size
            or not name.startswith((br"effect\fz_zthr",br"sound\se\fz_zthr"))):
            raise ValueError(f"invalid Thunder XL member {name!r}")
        data = zlib.decompress(arc[pos:pos+size])
        if len(data) != flags & 0x1fffffff:
            raise ValueError("unexpected Thunder XL member size")
        assets[name,kind] = data
    pel=assets[paths[0],0x5a525c16]
    seq=assets[paths[1],0x1bcc4966]
    if (len(pel)<16 or pel[:4]!=b"PEL\0" or struct.unpack_from("<I",pel,12)[0]!=9
        or seq[:4]!=b"SRQR" or seq[52:54]!=bytes([81,16])
        or assets[paths[1],0x15d782fb][:4]!=b"SBKR"
        or (paths[1]+br"\w23",0x79c47b59) not in assets):
        raise ValueError("original FX3016:1 layers or cue81 assets differ")
    return dict(members=count,layers=9,cue=81,sha256=hashlib.sha256(arc).hexdigest())


def read_thunder_common_archive(arc, runtime):
    import hashlib
    import struct
    import zlib

    member = br"player\mot\dongshu_thunder\common"
    name = arc[12:76].split(b"\0", 1)[0]
    kind, size, flags, pos = struct.unpack_from("<4I", arc, 76)
    if (arc[:8] != b"ARC\0\x11\0\x01\0" or name != member or kind != 0x76820d81
        or pos < 92 or pos + size > len(arc)
        or any(value not in runtime for value in (member, br"arc\dongshu\zenith_thunder_common", b"ZCPR"))):
        raise ValueError("Thunder common motion is missing from ARC or compiled runtime")
    lmt = zlib.decompress(arc[pos:pos + size])
    if len(lmt) != flags & 0x1fffffff or lmt[:8] != b"LMT\x00\x43\x00\x83\x00":
        raise ValueError("Thunder common motion LMT header differs")
    digest = hashlib.sha256(lmt).hexdigest()
    if digest != "bbddf7df93541069218667acfdb5507728a8787b13ac498d6f57cb4175863879":
        raise ValueError("Thunder common motion differs from the verified original conversion")
    offsets = struct.unpack_from("<131I", lmt, 8)
    if [i for i, value in enumerate(offsets) if value] != [0, 1, 2, 130]:
        raise ValueError("Thunder common motion slots differ")
    return {"members": 1, "sha256": hashlib.sha256(arc).hexdigest(), "lmt_sha256": digest,
            "recovery_played_slots": [2, 130], "air_assets_only_slots": [0, 1]}


def read_joint(argv):
    """Check exact selected artifacts and all declared shared hit-hook owners."""
    import argparse
    import hashlib
    import json
    import struct
    parser = argparse.ArgumentParser(description=read_joint.__doc__)
    parser.add_argument("--joint", nargs=2, metavar=("NRO", "SOURCE"), required=True)
    parser.add_argument("--consumer", nargs=3, metavar=("ROLE", "NRO", "SOURCE"),
                        required=True, action="append")
    parser.add_argument("--effect-api", action="store_true")
    parser.add_argument("--effect-archive")
    parser.add_argument("--sleep-archive")
    parser.add_argument("--absolute-freeze-archive", type=Path)
    parser.add_argument("--world-freeze-api", action="store_true")
    parser.add_argument("--water-elf", type=Path)
    args = parser.parse_args(argv)
    interface = (base / "api.rs").read_bytes()
    service = b"dongshu::FrontierHunterV1\0"
    standard = {
        "runtime": [
            b"dongshu::FrontierOriginalCrystalV1\0", b"dongshu::FrontierCrystalBindingV1\0",
            b"dongshu::FrontierHunterStateV1\0", b"dongshu::FrontierHunterClockV1\0",
            b"dongshu::FrontierLifeV1\0",
        ],
        "mi_ru": [b"dongshu::FrontierOriginalCrystalV1\0"],
        "frontier_skills": [b"GU_ZONE_ROW"],
    }
    if args.effect_api:
        standard["runtime"] += [b"dongshu::FrontierHunterEffectV1\0",b"dongshu::FrontierStatusApplicationV1\0",b"dongshu::FrontierNativeRulesV1\0",b"player\\mot\\dongshu_zenith\\crystal_paralysis\0"]
        standard["runtime"] += [b"dongshu::FrontierFireHealthV1\0", b"dongshu::FrontierDragonRecoveryV1\0"]
    if args.world_freeze_api:
        standard["runtime"] += [b"mhgu::WorldHunterPendingV1\0", b"dongshu::FrontierWorldSettlementV1\0",
            b"dongshu::FrontierFreezeQualificationV1\0", b"dongshu::FrontierFreezeViewV1\0",
            b"dongshu::FrontierFreezeNativeFactsV1\0"]
    seen_roles, seen_paths, rows = set(), set(), {}
    for role, nro, src in [("runtime", *args.joint), *args.consumer]:
        nro, src = Path(nro).resolve(), Path(src).resolve()
        if role in seen_roles or nro in seen_paths or not src.is_dir():
            raise ValueError(f"duplicate role/artifact or missing source: {role}, {src}")
        seen_roles.add(role)
        seen_paths.add(nro)
        data = nro.read_bytes()
        if len(data) < 32 or data[16:20] != b"NRO0" or struct.unpack_from("<I", data, 24)[0] != len(data):
            raise ValueError(f"invalid NRO layout: {nro}")
        if any(key not in data for key in [service, *standard.get(role, [])]):
            raise ValueError(f"missing compiled service/feature marker: {role}")
        rust = sorted(src.rglob("*.rs"))
        found, interfaces = Counter(), []
        for path in rust:
            raw = path.read_bytes()
            interfaces += [str(path.relative_to(src))] if raw == interface else []
            # Scan all declaration sites, including inactive features: consumers cannot own these hooks.
            for number in re.findall(r"\bhook\(\s*offset\s*=\s*0x([a-f0-9_]+)", raw.decode("utf-8-sig").lower()):
                offset = number.replace("_", "")
                if offset in hooks:
                    found[offset] += 1
        expected = Counter(hooks) if role == "runtime" else Counter()
        if not rust or found != expected:
            raise ValueError(f"shared hook declaration mismatch: {role} {dict(found)}")
        rows[role] = {
            "path": str(nro), "source": str(src), "size": len(data),
            "sha256": hashlib.sha256(data).hexdigest(),
            "shared_hooks": dict(found), "exact_local_api_copies": interfaces,
        }
    if not {"mi_ru", "unknown_23605", "frontier_skills"} <= seen_roles:
        raise ValueError("joint crystal readback requires all three current consumers")
    result={"artifacts":rows,"scope":"static NRO markers and Rust hook declarations; not an installed or runtime test"}
    if args.effect_archive:
        arc=Path(args.effect_archive).resolve()
        raw=arc.read_bytes()
        marker=b"player\\mot\\dongshu_zenith\\crystal_paralysis"
        sha=hashlib.sha256(raw).hexdigest()
        if raw[:4]!=b'ARC\0' or raw[4:8]!=bytes((17,0,1,0)) or marker not in raw or sha!="4f03de0f9b13edcd0fd1d7813b9080bc2b6e70f6bf3c58bd7228282946f02182":
            raise ValueError("shared residual ARC does not match the proven original binding")
        result["effect_archive"]={"path":str(arc),"sha256":sha,"bytes":len(raw),"member":marker.decode()}
    if args.sleep_archive:
        sleep=Path(args.sleep_archive).resolve()
        raw=sleep.read_bytes()
        tag=br"player\mot\dongshu_sleep\heavy_sleep"
        manifest=Path(base/'dist/status-support/optional-unregistered-resources/zenith-heavy-sleep-readback.json')
        expected=json.loads(manifest.read_text(encoding='utf8'))
        actual=hashlib.sha256(raw).hexdigest()
        if (raw[:8]!=b'ARC\0\x11\0\x01\0' or tag+b'\0' not in raw or
            actual!=expected["archive_sha256"] or len(raw)!=expected["archive_bytes"] or
            expected["archive_member"]!=tag.decode() or len(expected["clips"])!=10):
            raise ValueError("heavy sleep ARC binding differs from readback")
        if (b'dongshu::FrontierHeavySleepV1\0' not in Path(args.joint[0]).read_bytes() or
            b'ZSLP' not in Path(args.joint[0]).read_bytes() or b'FSL1' not in interface):
            raise ValueError("heavy sleep FSL1 controller/read endpoint missing in NRO")
        result["sleep_archive"]={"path":str(sleep),"sha256":actual,"bytes":len(raw),"member":tag.decode()}
    if args.world_freeze_api:
        nro=Path(args.joint[0]).resolve()
        package=nro.parents[3]
        assert not any("elzelion_freeze" in x.name.lower() for x in package.rglob("*.arc"))
        data=nro.read_bytes()
        if not all(marker in data for marker in (b'ELZF', br"arc\dongshu\elzelion_freeze_hunter")):
            raise ValueError("shared freeze effect or private ARC route missing in NRO")
        result["world_freeze"]={"world_requires_real_pending":"WHP1", "published_receipts":"FWS1",
            "world_requires_real_qualification":"FFQ1", "published_playback":"FFV1",
            "direct_effect":"FHE1/ELZF (monster-confirmed ground route, shares controller and FHS1)",
            "direct_world_provenance":False,
            "native_facts":"FFN1 (read-only, not contact or resistance)",
            "world_observation_on_existing_settle":True, "no_extra_world_hit_hooks":True,
            "no_elzelion_freeze_assets_packaged":True,"world_providers_and_real_motion_not_supplied":True}
    if args.effect_api:
        result["zenith_fire"]={"request":"FHE1/ZFIR","frame_source":"FFH1","frame_source_included":False}
        result["zenith_dragon"]={"request":"FHE1/ZDRG","recovery":"FDR1","recovery_host_included":False}
    if args.absolute_freeze_archive:
        result["absolute_freeze_archive"] = read_absolute_freeze_archive(
            args.absolute_freeze_archive.read_bytes(), Path(args.joint[0]).read_bytes())
    if args.water_elf:
        # Verify the native settlement site and the actual emitted ARM adapter.
        native=(base.parent/'reference/mhgu/main.elf').read_bytes()
        anchor=bytes.fromhex('f00093e1100a01eec11ab8ee')
        assert native.count(anchor)==1
        text=native.index(anchor)-0x179218
        if args.effect_api:
            protection=(0x27c708,"c42301e3020090e7040080e2")
            uses={0x2f815c:"34a09de528409de5",0x2fb04c:"7000ffe6190050e3",
                0x2fb074:"b010d4e1000097e5",0x2fb094:"36ff2fe1",
                0x2f8790:"5510a0e3000050e36d100013b010c8e1",
                0x2d74fc:"0400a0e10110a0e3552fa0e3",
                0x2d752c:"0400a0e10110a0e36e20a0e3",
                0x2d6084:"0400a0e108d08de27040bde8cb9300ea"}
            for address,head in [protection,*uses.items()]:
                if native[text+address:text+address+len(head)//2].hex()!=head:
                    raise ValueError(f"native status or medicine entry differs at {address:#x}")
            result["status_application"]={"entry":"FHA1","legacy":"FHE1/FHN1",
                "shared_native_resistance":"0x27c708 equipment aggregates, fire/water/dragon",
                "shared_original_qualification":"FHP2 (optional)", "site":"0x2f815c"}
            data=Path(args.joint[0]).read_bytes()
            if not all(name in data for name in (b"Potent Antidote\0", b"Anti-venom Fluid\0")):
                raise ValueError("dedicated medicine registrations missing in NRO")
            result["cure_items"]={"bad_poison":30674,"zenith_venom":33607,"ward_source_steps":900,
                "drink_action":"1:85 or 1:109 via 1:110/1:340","inventory_commit":"0x2fb098"}
            if args.world_freeze_api:
                blast_sites = {0x2a645c: "30482de9028b2ded", 0x2ef4a0: "010056e3f000d8a1",
                               0x2d38c0: "36ff2fe1", 0x2864c4: "c42301e3020090e7"}
                for address, head in blast_sites.items():
                    actual = native[text+address:text+address+len(head)//2].hex()
                    if actual != head:
                        raise ValueError(f"EBLS native site {address:#x}: {actual} != {head}")
                getter = 0x26935c
                burst = 0x2f1b64
                if native[text+getter:text+getter+8].hex() != "502802e3020090e7" or (
                    native[text+burst:text+burst+8].hex() != "104c2de908b08de2"
                ):
                    raise ValueError("EBLS presentation native signature changed")
                queries = (
                    (0xe3a0120e, (0x44f45c, 0x451fa4, 0x45a238)),
                    (0xe3a01202, (0x44f6c8, 0x4520f0, 0x45a490)),
                    (0xe3a01101, (0x44f7b0, 0x452138, 0x45a578)),
                )
                for setter, sites in queries:
                    for pc in sites:
                        if struct.unpack_from("<4I", native, text+pc-16) != (
                            setter, 0xe59021b4, 0xe1a00005, 0xe12fff32
                        ):
                            raise ValueError(f"EBLS particle-only getter changed at {pc:#x}")
                cases = struct.unpack_from("<73i", native, text + 0x2ef4cc)
                kinds = [i+2 for i, delta in enumerate(cases) if 0x2ef4cc+delta==0x2ef5fc]
                if kinds != [2,3,10,13,30,31,49,74]:
                    raise ValueError(f"unexpected original GU blast reaction list: {kinds}")
                if b'ABFZ' in data:
                    faint_sites = {
                        0x2f0d0c: 'f03490e50500a0e133ff2fe1',
                        0x2f0d20: '0100a0e32510a0e3100811e14600000a',
                        0x2f0e4c: 'f000d9e1000050e30b0000ca',
                        0x2f0ef8: '3e42ffeb',
                        0x1691c4: '3100d4e5010010e31300000a',
                        0x539f74: '200001e3101001e3105a94ed',
                        0x2a7af4: '040401e30000b5e7010084e70400a0e1007085e5',
                    }
                    for address, signature in faint_sites.items():
                        if native[text+address:text+address+len(signature)//2].hex() != signature:
                            raise ValueError(f'ABFZ native faint site differs at {address:#x}')
                    if b'FRK1' not in interface or b'dongshu::FrontierAbsoluteFreezeRekindleV1\0' not in data:
                        raise ValueError("absolute freeze rekindle endpoint missing")
                    phoff, = struct.unpack_from("<I",native,28)
                    ph_size, ph_count = struct.unpack_from("<HH",native,42)
                    pad_table = 0x162aa24
                    segments = (struct.unpack_from("<8I",native,phoff+i*ph_size) for i in range(ph_count))
                    segment = next(p for p in segments if p[0]==1 and p[2]<=pad_table<p[2]+p[4])
                    pad_offset = segment[1]+pad_table-segment[2]
                    mapped = sorted(bit for _,bit in struct.iter_unpack("<II",native[pad_offset:pad_offset+25*8])
                                    if 0x10<=bit<=0x800000)
                    if mapped != [1<<b for b in range(4,24)]:
                        raise ValueError("GU absolute freeze gameplay edge map differs")
                    result['absolute_freeze'] = {
                        'request': 'FHA1/ABFZ', 'controller': '16:0x81c5',
                        'native_hp_debit': '0x2f0c9c class 1',
                        'native_faint': '0x2c17f8',
                        'ordinary_guts_classes': [0, 2, 5],
                        'native_signatures_checked': len(faint_sites),
                        'positive_input_mask': '0x00fffff0',
                        'airborne_groundfall_slots': [4,5,8,25,36,139],
                        'shatter_rekindle': 'FRK1, authoritative skill claim and native mode 1 HP restore',
                        'rekindle_provider_included': False,
                    }
                result["enhanced_blast"] = {"direct": "FHA1/EBLS", "evasion": "0x2a645c",
                    "reaction": "0x2ef4a0", "resolved_reactions": kinds,
                    "deodorant_item": 74, "inventory_commit": "0x2d38c4",
                    "stock_peer_path": native_blast_peer_path(),
                    "presentation":{"getter":hex(getter), "burst":hex(burst),
                                    "particle_return_sites":[hex(pc) for _, sites in queries for pc in sites],
                                    "stages_from_source_steps":[0,60,120]}}
            dragon_native = {0x2a451c: "f0482de90250a0e10160a0e1",
                             0x2a48c8: "7510bfe60020a0e3f03490e50400a0e133ff2fe1"}
            for address, head in dragon_native.items():
                if native[text+address:text+address+len(head)//2].hex() != head:
                    raise ValueError(f"native Dragon XL ordinary recovery differs at {address:#x}")
            dragon_full = [0x2fb844, 0x2fbfcc, 0x2fc508, 0x2fc540, 0x2fc758]
            for address in dragon_full:
                if native[text+address:text+address+8].hex() != "b00097e1b10087e1":
                    raise ValueError(f"native Dragon XL full recovery differs at {address:#x}")
            result["zenith_dragon"]["direct_full_hp_commits"] = list(map(hex, dragon_full))
            result["zenith_dragon"]["ordinary_positive_hp_commit"] = "0x2a451c mode 0"
            fire_native={"hp_debit": (0x2f0c9c,"f0472de90270a0e1"), "effective_cap": (0x2a490c,"70402de90260a0e1")}
            for label,(address,head) in fire_native.items():
                if native[text+address:text+address+8].hex()!=head:
                    raise ValueError(f"native Zenith fire {label} differs")
                result["zenith_fire"][label]=hex(address)
        assert native[text+0x2a3f6c:text+0x2a3f74].hex()=='e00301e3181a9fed'
        assert struct.unpack_from('<I',native,text+0x2a3fd8)==(0,)
        elf=args.water_elf.read_bytes()
        assert elf[:6]==b'\x7fELF\x01\x01' and struct.unpack_from('<H',elf,18)==(40,)
        shoff=struct.unpack_from('<I',elf,32)[0]
        shsize, count=struct.unpack_from('<HH',elf,46)
        sections=[struct.unpack_from('<10I',elf,shoff+i*shsize) for i in range(count)]
        _,_,_,_,offset,length,link,_,_,entsize=next(s for s in sections if s[1]==2)
        strings_offset, strings_size=sections[link][4:6]
        strings=elf[strings_offset:strings_offset+strings_size]
        callbacks=[]
        dragon_callbacks=[]
        dragon_full_callbacks=[]
        blast_callbacks=[]
        blast_view_callbacks=[]
        for at in range(offset,offset+length,entsize):
            name,addr,size,info,_,section=struct.unpack_from('<IIIBBH',elf,at)
            label=strings[name:strings.index(b'\0',name)]
            if b'blast_presentation10read_flags' in label or b'blast_presentation14particle_flags' in label:
                blast_view_callbacks.append(size)
            if b'blast_runtime8reaction' in label or b'blast_runtime7evasion' in label:
                blast_callbacks.append(size)
            if b'zenith_dragon15full_recovery_' in label:
                dragon_full_callbacks.append(size)
            if b'zenith_dragon14recovery_entry' in label:
                dragon_callbacks.append(size)
            if b'zenith_water' not in label or b'commit' not in label or info&15!=2:
                continue
            sec=sections[section]
            start=sec[4]+addr-sec[3]
            callbacks.append(elf[start:start+size])
        if args.effect_api:
            if len(dragon_callbacks) != 1 or not dragon_callbacks[0]:
                raise ValueError("compiled Dragon XL recovery detour missing or duplicated")
            result["zenith_dragon"]["ordinary_recovery_detour_bytes"] = dragon_callbacks[0]
            if len(dragon_full_callbacks) != 5 or any(not size for size in dragon_full_callbacks):
                raise ValueError("compiled Dragon XL full recovery detours missing or duplicated")
            result["zenith_dragon"]["direct_full_recovery_detour_bytes"] = sorted(dragon_full_callbacks)
        if args.world_freeze_api:
            if len(blast_callbacks) != 2 or any(not size for size in blast_callbacks):
                raise ValueError(f"EBLS compiled native adapters missing: {blast_callbacks}")
            result["enhanced_blast"]["native_adapter_bytes"] = blast_callbacks
            if len(blast_view_callbacks) != 2 or any(not size for size in blast_view_callbacks):
                raise ValueError(f"EBLS compiled presentation adapters missing: {blast_view_callbacks}")
            result["enhanced_blast"]["presentation"]["adapter_bytes"] = blast_view_callbacks
        mag_data = Path(args.joint[0]).read_bytes()
        mag_marker = b"dongshu::FrontierMagneticPulseV1\0"
        if args.world_freeze_api and mag_marker in mag_data:
            sites = {
                0x49c0c:"00482de918d04de202c0a0e1",
                0x539efc:"101001e3070a90ed101a90ed",
                0x539f4c:"10402de9028b2ded0040a0e1",
                0x2e8b04:"104c2de908b08de240d04de2",
                0x2f80f8:"f0472de908d04de2",
                0x2f8778:"0100a0e30129a0e30030a0e3",
                0x2fb098:"0700a0e1e810a0e3072dfeeb",
                0x3015e0:"f0412de908d04de20080a0e1",
            }
            for at,head in sites.items():
                if native[text+at:text+at+len(head)//2].hex()!=head:
                    raise ValueError(f"magnetism native signature differs at {at:#x}")
            if b"MAGN" not in mag_data or b"Raviente Red Blood\0" not in mag_data:
                raise ValueError("magnetism or its compiled red blood registry missing")
            result["magnetism"] = {
                "mark":"FHA1/MAGN, parameter 64 or 81",
                "pulse":"FMP1, actual source selector and point",
                "mapped_pulse":"FMP2; shared FMP1 event deduplication",
                "native_item_gate":"0x2f80f8",
                "native_ground_and_air_sweep":"0x49c0c",
                "native_motion_integration":"0x539efc",
                "native_drinking_commit":"0x2fb098",
                "native_signatures_checked":len(sites),
            }
        frozen_ice = Path(args.joint[0]).read_bytes()
        if args.world_freeze_api and b"ZTHR" in frozen_ice:
            thunder_sites = {
                0x275a68: "f0472de90270a0e1", 0x2fb098: "0700a0e1e810a0e3",
                0x3015e0: "f0412de908d04de2", 0x2a451c: "f0482de90250a0e1",
                0x2f0c9c: "f0472de90270a0e1", 0x2c17f8: "061502e3b11090e1",
                0x2bd938: "f0482de9028b2ded", 0x950bcc: "0600d0e55001e0e7",
                0x53a06c: "70402de9068b2ded",
            }
            for address, expected in thunder_sites.items():
                if native[text+address:text+address+len(expected)//2].hex()!=expected:
                    raise ValueError(f"Thunder XL native anchor differs: {address:#x}")
            if b"ZCPR" in frozen_ice:
                address = 0x16b3e4
                assert native[text+address:text+address+16].hex() == "0510a0e10720a0e1d10100eb016086e2"
            result["zenith_thunder"]={"entry":"FHA1/ZTHR parameters 0, 1", "resist_slot":24,
                "start_resist":55, "prime_steps":1800, "nulberry_gu_id":305,
                "solo_motion_requests":[1024,1010],"motion_completion_provenance":"950bcc(actor+1200)",
                "solo_control_slot":"16:0x81c6","team_without_rescue":"retain primed",
                "native_signatures_checked":len(thunder_sites)}
        ice_debit_adapter = bytes.fromhex("101a00ee0110a0e312ff2fe1")
        if args.world_freeze_api and ice_debit_adapter in frozen_ice:
            ice_sites = {
                0x2a3e50: "30482de9028b2ded",
                0x2a5ce4: "30482de9068b2ded",
                0x2fc45c: "330400eb",
                0x16be9c: "173300eb0100d8e50219a0e3",
                0x27c708: "c42301e3020090e7",
                0xe173c: "810080e0c71fa0e3f10090e1",
            }
            for offset, expected in ice_sites.items():
                if native[text+offset:text+offset+len(expected)//2].hex()!=expected:
                    raise ValueError(f"ZICE native anchor differs at {offset:#x}")
            if b"ZICE" not in frozen_ice or b"dongshu::FrontierStatusApplicationV1\0" not in frozen_ice:
                raise ValueError("ZICE/FHA1 runtime marker missing")
            result["zenith_ice"] = {
                "entry":"FHA1/ZICE parameter 0",
                "ice_gu_slot":25, "thunder_gu_slot":24,
                "resistance_gu_base":800, "resistance_threshold":55,
                "stamina_signed_commit":"0x2a3f6c",
                "ice_passive_gu_mode":"0x2a3e50 mode 1",
                "native_continuous_refund_not_sampled_mid_commit":"0x2a5ce4",
                "valid_final_stamina_gu_range":"[0,2)",
                "friendly_melee_contact":"0x16bea0",
                "nulberry_id":305, "native_nulberry_effect":"0x2fc45c",
                "native_signatures_checked":len(ice_sites),
                "compiled_passive_adapter_bytes":len(ice_debit_adapter),
            }
        assert len(callbacks)==1 and callbacks[0] in Path(args.joint[0]).read_bytes()
        # These instructions replay the displaced MOVW and VFP zero load.
        assert bytes.fromhex('e00301e30010a0e3101a01ee') in callbacks[0]
        result['zenith_water']={'native_commit':'0x2a3f6c','continues_at':'0x2a3f74',
            'arm_adapter_bytes':len(callbacks[0]),'installs_on_first_qualified_hit':True,
            'content_hit_producer_included':False}
    print(json.dumps(result,indent=2,ensure_ascii=False))

def native_blast_peer_path():
    """Check stock blast presentation, propagation, and the separate self debit."""
    import struct
    native = (base.parent / "reference/mhgu/main.elf").read_bytes()
    anchor = bytes.fromhex("f00093e1100a01eec11ab8ee")
    if native.count(anchor) != 1:
        raise ValueError("native text anchor differs")
    text = native.index(anchor) - 0x179218
    calls = {
        0x2a521c: 0x2f1b64, 0x2a5248: 0x2f0c9c,
        0x2ef684: 0x278ce8, 0x2ef6ac: 0x203dcc, 0x2ef6d0: 0x2f0c9c,
        0x2f1c04: 0x278ce8, 0x2f1c2c: 0x203dcc, 0x203e3c: 0x9fc3d8,
        0x20c36c: 0x278ce8, 0x278dc0: 0x48c4f0,
        0x4625ac: 0x4a1d34, 0x4625d4: 0x4a1e50, 0x462630: 0x4a2304,
    }
    for pc, target in calls.items():
        word, = struct.unpack_from("<I", native, text+pc)
        disp = (word & 0xffffff) << 8
        disp = (disp - (1 << 32) if disp & (1 << 31) else disp) >> 8
        if (word >> 25) & 7 != 5 or pc + 8 + 4 * disp != target:
            raise ValueError(f"GU blast native branch changed at {pc:#x}")
    return {"stock_native_calls_checked": len(calls), "broadcast": "0x203dcc",
            "receive": "0x20c30c", "peer_behavior": "stock explosion presentation",
            "peer_hp_debit": False, "ebls_self_hp": 50}


def read_package(argv):
    """Read all files and saved compatibility claims from a sealed T120 ZIP."""
    import argparse
    import hashlib
    import json
    import struct
    import zipfile

    parser = argparse.ArgumentParser(description=read_package.__doc__)
    parser.add_argument("--package", required=True, type=Path)
    parser.add_argument("--ice-consumer", type=Path)
    parser.add_argument("--durf-consumer", type=Path)
    parser.add_argument("--native-blast", action="store_true")
    args = parser.parse_args(argv)
    with zipfile.ZipFile(args.package) as archive:
        bad = archive.testzip()
        if bad:
            raise ValueError(f"bad ZIP member: {bad}")
        manifest = json.loads(archive.read("manifest.json"))
        entries = manifest["files"]
        if Counter(archive.namelist()) != Counter([*entries, "manifest.json"]):
            raise ValueError("ZIP members differ from manifest")
        for name, expected in entries.items():
            data = archive.read(name)
            if len(data) != expected["bytes"] or hashlib.sha256(data).hexdigest() != expected["sha256"]:
                raise ValueError(f"sealed member differs from manifest: {name}")
        mod = json.loads(archive.read("gu-mod.json"))
        if (mod["version"] != manifest["version"] or mod["requires"] != manifest["requires"]
            or f"-v{mod['version']}-" not in args.package.name):
            raise ValueError("version or dependencies disagree")
        providers = [name for name in entries if name.startswith("mods/") and name.endswith(".nro")]
        if len(providers) != 1 or entries[providers[0]]["sha256"] != manifest["runtime_sha256"]:
            raise ValueError("expected one shared runtime with the declared hash")
        data = archive.read(providers[0])
        if data[16:20] != b"NRO0" or struct.unpack_from("<I", data, 24)[0] != len(data):
            raise ValueError("invalid packaged runtime")
        readback = json.loads(archive.read("readback.json"))
        checked = {"package": str(args.package.resolve()), "version": mod["version"],
                   "members": len(entries) + 1, "shared_providers": len(providers)}
        if args.native_blast:
            checked["enhanced_blast"] = native_blast_peer_path()
        if "magnetism" in readback:
            magnet = readback["magnetism"]
            sources = json.loads(archive.read("source-settings-readback.json"))
            contacts = [(r["family"],r["row"],r["reaction"]) for r in sources if r["status"] == "magnetism"]
            items = next(r["samples"] for r in sources if r["status"] == "magnetism_red_blood")
            expected_items = [(4398,24398,99,60000)] * 2
            actual_items = [(r["source_id"],r["gu_custom_id"],r["source_carry"],r["source_sell"]) for r in items]
            if contacts != [(99,7,68),(99,8,81),(99,19,64),(99,48,65),(99,49,66),(99,50,2)] or actual_items != expected_items:
                raise ValueError("sealed magnetic contacts or cure identity differs")
            if any(tag not in data for tag in (b"MAGN",b"dongshu::FrontierMagneticPulseV1\0",b"Raviente Red Blood\0")):
                raise ValueError("sealed magnetism application or item marker missing")
            if "original_archives" in magnet:
                if b"dongshu::FrontierMagneticPulseV2\0" not in data:
                    raise ValueError("missing sealed mapped-plane FMP2 service")
                for flavor in MAGNETISM_ARCHIVES:
                    arc, = [name for name in entries if name.endswith(f"/arc/dongshu/magnetism_{flavor}.arc")]
                    if read_magnetic_archive(archive.read(arc), data, flavor) != magnet["original_archives"][flavor]:
                        raise ValueError(f"sealed magnetic ARC readback differs: {flavor}")
            if "type19_motion" in magnet and read_type19_motion(data) != magnet["type19_motion"]:
                raise ValueError("sealed type19 motion differs from readback")
            if "gu_field_tuning" in magnet:
                if read_magnetic_tuning() != magnet["gu_field_tuning"]:
                    raise ValueError("sealed magnetic field tuning differs")
            checked["magnetism"] = magnet
        if "zenith_thunder" in readback:
            thunder = readback["zenith_thunder"]
            zthr_entries = [name for name in entries if name.endswith("/arc/dongshu/zenith_thunder_fx.arc")]
            if len(zthr_entries) != 1 or read_thunder_archive(archive.read(zthr_entries[0]), data) != thunder["presentation"]:
                raise ValueError("sealed Thunder XL archive differs")
            source = json.loads(archive.read("source-settings-readback.json"))
            rows = [r for r in source if r["status"] == "zenith_thunder_collapse"]
            if [(r["family"],r["row"],struct.unpack_from("<2I",bytes.fromhex(r["raw"]),16)) for r in rows] != [
                (315,0,(30,10))
            ]:
                raise ValueError("sealed original cardiac cap source differs")
            if "common_motion" in thunder:
                common = [name for name in entries if name.endswith("/arc/dongshu/zenith_thunder_common.arc")]
                if len(common) != 1 or read_thunder_common_archive(archive.read(common[0]), data) != thunder["common_motion"]:
                    raise ValueError("Thunder common motion differs from package readback")
            checked["zenith_thunder"] = thunder
        if "zenith_ice" in readback:
            ice = readback["zenith_ice"]
            source = json.loads(archive.read("source-settings-readback.json"))
            actual = {r["status"]: (r["family"], r["row"], struct.unpack_from("<4I",bytes.fromhex(r["raw"]),16))
                      for r in source if r["status"] in ("zenith_ice_xl","zenith_thunder_xl")}
            if b"ZICE" not in data or actual != {
                "zenith_ice_xl": (999,21,(4500,2,2,90)),
                "zenith_thunder_xl": (999,22,(1800,0,0,0)),
            }:
                raise ValueError("sealed Ice/Thunder source data or ZICE relay differs")
            checked["zenith_ice"] = ice
        if "absolute_freeze" in readback:
            absolute = readback["absolute_freeze"]
            source = json.loads(archive.read("source-settings-readback.json"))
            hits = [r for r in source if r["status"] == "absolute_freeze"]
            skills = next(r["samples"] for r in source if r["status"] == "absolute_freeze_resistance")
            if (b"ABFZ" not in data or b"dongshu::FrontierStatusApplicationV1\0" not in data or
                [r["row"] for r in hits] != absolute["source_rows"] or
                not all((r["family"], r["reaction"], r["source_mask"]) == (145,152,"0x104000") for r in hits) or
                len(skills) != 2 or skills[0]["raw"] != skills[1]["raw"] or
                not all(r["duration_by_tier"] == absolute["duration_by_tier"] for r in skills)):
                raise ValueError("sealed absolute freeze contact, protection or ABI differs")
            checked["absolute_freeze"] = absolute
            if "absolute_freeze_archive" in readback:
                fx = [n for n in entries if n.endswith("/arc/dongshu/absolute_freeze_fx.arc")]
                if len(fx) != 1:
                    raise ValueError("single absolute freeze ARC required under the shared romfs")
                asset = read_absolute_freeze_archive(archive.read(fx[0]), data)
                asset["routes"] = [list(route) for route in asset["routes"]]
                if asset != readback["absolute_freeze_archive"]:
                    raise ValueError("absolute freeze visual archive differs from build readback")
                checked["absolute_freeze_archive"] = asset

        if args.ice_consumer:
            compatible = readback["ice_fatalis_ordinary_1.0.0"]
            consumer = args.ice_consumer.read_bytes()
            if hashlib.sha256(consumer).hexdigest() != compatible["sha256"]:
                raise ValueError("installed ice consumer differs from compatibility readback")
            marker = b"dongshu::FrontierNativeRulesV1\0"
            if marker not in consumer or marker not in data:
                raise ValueError("missing FHN1 ABI marker")
            rows = compatible["fhn1_rows"]
            for hde, source in rows.items():
                record = struct.pack("<III4sI", int(hde), source, 2, b"BRKP", 0x100000)
                if consumer.count(record) != 1:
                    raise ValueError(f"missing or duplicate installed ice FHN1 row {hde}")
            checked["installed_ice_fhn1_rows"] = len(rows)
        if args.durf_consumer:
            expected = readback["frostbite"]["ice_candidate"]
            candidate = args.durf_consumer.read_bytes()
            if (hashlib.sha256(candidate).hexdigest() != expected["sha256"] or
                manifest["compatibility"]["ice_fatalis_ordinary_1.0.16"] != expected):
                raise ValueError("DURF consumer differs from its versioned compatibility record")
            for marker in (b"DURF", b"dongshu::FrontierHunterEffectV1\0"):
                if marker not in candidate or marker not in data:
                    raise ValueError("missing DURF effect or FHE1 ABI marker")
            source = (base.parent / "ice-fatalis/ordinary-plugin/src/lib.rs").read_text(encoding="utf-8-sig")
            legacy = (base / "frost_runtime.rs").read_text(encoding="utf-8-sig")

            def doses(body, arm):
                result = {}
                for expression, amount in re.findall(arm, body):
                    for part in expression.replace(" ", "").split("|"):
                        limits = list(map(int, part.split("..=")))
                        result.update((str(row), int(amount)) for row in range(limits[0], limits[-1] + 1))
                return result

            producer = source.split("fn dose(row:u32)", 1)[1].split("pub fn bind", 1)[0]
            fallback = legacy.split("let dose = match fact.event.row", 1)[1].split("stock_protection", 1)[0]
            for body, pattern in ((producer, r"(\d[\d.=| ]*)=>Some\((\d+)\)"),
                                  (fallback, r"(\d[\d.=| ]*)=> (\d+),")):
                if doses(body, pattern) != expected["dose_by_hde"]:
                    raise ValueError("producer, shared fallback and packaged dose rows disagree")
            checked["ice_candidate_durf_rows"] = len(expected["dose_by_hde"])
            checked["ice_candidate_always_eligible_hde"] = expected["all_phase_breath_hde"]

    print(json.dumps(checked, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    import sys
    if "--package" in sys.argv:
        read_package(sys.argv[1:])
        raise SystemExit(0)
    if "--joint" in sys.argv:
        read_joint(sys.argv[1:])
        raise SystemExit(0)

    for name,folder in [('frontier_hunter_runtime','runtime'),('mi_ru','mi-ru/plugin'),('unknown_23605','unknown-23605/plugin'),('frontier_skills','frontier-skills/plugin')]:
        nro=(base/'dist'/f'{name}.nro').read_bytes()
        assert nro[16:20]==b'NRO0' and b'dongshu::FrontierHunterV1\0' in nro,name
        files=base/folder/'src'
        assert (files/('api.rs' if folder=='runtime' else 'fhr.rs')).read_bytes()==(base/'api.rs').read_bytes()
        found=Counter(offset for p in files.rglob('*.rs') for offset in re.findall(r'hook\(\s*offset\s*=\s*0x([a-f0-9]+)',p.read_text(encoding='utf-8-sig').lower()) if offset in hooks)
        assert found==(Counter(hooks) if folder=='runtime' else Counter()),(name,found)
        print(name,len(nro),'NRO0 FHR1',dict(found))
    assert b'dongshu::FrontierLifeV1\0' in (base/'dist/frontier_hunter_runtime.nro').read_bytes()
    assert b'dongshu::FrontierHunterStateV1\0' in (base/'dist/frontier_hunter_runtime.nro').read_bytes()
    assert (base/'independent.rs').read_bytes()==(base/'runtime/src/independent.rs').read_bytes()
    mi=base/'mi-ru'
    assert '131 => &[16, 18]' in (mi/'release/routes.rs').read_text(encoding='utf8')
    tactics=(mi/'plugin/src/tactics.rs').read_text(encoding='utf8')
    assert 'sample >= 200. || sample >= 156. && crate::mi_status::any_restrained(ctx,0xb4)' in tactics
    assert 'any_restrained(ctx,0xb4) => 57' in tactics
    world=(mi/'plugin/src/source_world.rs').read_text(encoding='utf8')
    f18=world[world.index('(131, 18)'):world.index('(131, 16)')]
    assert 'restrained(ctx,0x74).into_iter().flatten()' in f18
    assert 'scaled(ctx,row,point,1.,elapsed)' in f18

