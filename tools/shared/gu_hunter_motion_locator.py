"""Locate hunter motion banks and report slot metadata without exporting clips."""
import argparse
import json
import os
from pathlib import Path
import re
import struct
import sys


def selector(text):
    try:
        action, group, slot = map(int, text.split(":"))
        if min(action, group, slot) >= 0:
            return action, group, slot
    except ValueError:
        pass
    raise argparse.ArgumentTypeError("Use ACTION:GROUP:SLOT with nonnegative numbers")


def bank_report(path, requests, unpack_parts):
    row = {"path": str(path)}
    try:
        with path.open("rb") as stream:
            if stream.read(4) == b"ecd\x1a":
                return dict(row, status="opaque_ecd")
            stream.seek(0)
            data = stream.read()
        directory_end = struct.unpack_from('<I', data, 4)[0]
        if not 8 <= directory_end <= len(data) or directory_end % 8:
            raise ValueError('Invalid MOT/AAN directory length')
        banks = unpack_parts(data)
        slots = []
        for action, group, slot in requests:
            if group >= len(banks) or slot >= len(banks[group]):
                status = "out_of_range"
            elif banks[group][slot] is None:
                status = "empty"
            else:
                status = "present"
            slots.append(dict(action=action, group=group, slot=slot, status=status))
        return dict(row, status="readable", group_sizes=list(map(len, banks)), slots=slots)
    except OSError as error:
        return dict(row, status="unavailable", error=str(error))
    except (ValueError, struct.error, OverflowError) as error:
        return dict(row, status="unreadable_bank", error=str(error))


def locate(args, unpack_parts):
    name = re.compile(rf"(?<!\w){re.escape(args.species)}(?=[_.-]|$)", re.I)
    extensions = {".pac", ".mot", ".aan", ".arc"}
    candidates = {}
    root_errors = []
    for root in args.root:
        if not root.is_dir():
            root_errors.append({"root": str(root), "error": "not a directory"})
            continue
        def record_error(error):
            root_errors.append({"root": str(root), "error": str(error)})
        for directory, _, files in os.walk(root, onerror=record_error):
            for file in files:
                path = Path(directory, file)
                if path.suffix.lower() not in extensions or not name.search(path.name):
                    continue
                try:
                    with path.open("rb") as stream:
                        status = "opaque_ecd" if stream.read(4) == b"ecd\x1a" else "candidate"
                except OSError:
                    status = "unavailable"
                candidates[str(path.resolve())] = status
    history = []
    for path in args.history:
        try:
            for number, line in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
                if args.species.lower() in line.lower() or any(
                    re.search(rf"\b{action}\b", line) for action, _, _ in args.slot
                ):
                    history.append(dict(path=str(path), line=number, text=line.strip()))
        except (OSError, UnicodeError) as error:
            history.append(dict(path=str(path), error=str(error)))
    banks = [bank_report(path, args.slot, unpack_parts) for path in args.bank]
    references = [
        bank_report(path, [(action, *divmod(action, 100)) for action, _, _ in args.slot], unpack_parts)
        for path in args.reference
    ]
    readable = [bank for bank in banks if bank["status"] == "readable"]
    results = []
    for index, (action, group, slot) in enumerate(args.slot):
        hits = [bank["path"] for bank in readable if bank["slots"][index]["status"] == "present"]
        status = "present_in_declared_bank" if hits else (
            "not_found_in_readable_banks" if readable else "no_readable_declared_bank"
        )
        results.append(dict(action=action, group=group, slot=slot, status=status, banks=hits))
    return dict(species=args.species, results=results, banks=banks, references=references,
                candidates=[dict(path=path, status=status) for path, status in sorted(candidates.items())],
                root_errors=root_errors, history=history)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("species", help="Source species name, e.g. em166")
    parser.add_argument("--slot", type=selector, action="append", required=True,
                        help="ACTION:GROUP:SLOT from original playback evidence. Repeat for each slot.")
    parser.add_argument("--root", type=Path, action="append", default=[],
                        help="Search this directory recursively for matching filenames.")
    parser.add_argument("--history", type=Path, action="append", default=[],
                        help="Read a UTF-8 conversion log or manifest for matching lines.")
    parser.add_argument("--bank", type=Path, action="append", default=[],
                        help="A readable MOT/AAN bank whose source you have identified.")
    parser.add_argument("--reference", type=Path, action="append", default=[],
                        help="Public or weapon bank for comparison, using public +100 IDs only.")
    parser.add_argument("--workshop", type=Path,
                        default=Path(__file__).resolve().parents[2] / "MHF cn" / "equipment_workshop",
                        help="Directory containing the existing hunter_motion and tool_activity modules.")
    args = parser.parse_args()
    sys.path.insert(0, str(args.workshop.resolve()))
    from hunter_motion import unpack_parts
    from tool_activity import job

    with job(Path(__file__).name, f"Locate hunter motions for {args.species}", total=1):
        print(json.dumps(locate(args, unpack_parts), ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
