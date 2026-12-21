"""Add the optional FNH1 endpoint to the existing FHR hooks."""
from pathlib import Path
import sys


def apply(source):
    patches = (
        ("mod api;", """mod api;
use api as hunter;
#[path="../../../dongshu-Frontier-SDK/src/hit_receipt.rs"]
mod hit_receipt;
#[path="../../native_hit_receipt.rs"]
mod native_hit_receipt;"""),
        ("extern \"C\" fn clear_hunter(h:u32){", """extern "C" fn clear_hunter(h:u32){
    native_hit_receipt::forget_hunter(h);"""),
        ("extern \"C\" fn retire(owner:u32){", """extern "C" fn retire(owner:u32){
    native_hit_receipt::retire(owner);"""),
        ("!o.independent.contains_key(&(e.row,effect)));",
         "effect!=native_hit_receipt::TRACK && !o.independent.contains_key(&(e.row,effect)));"),
        ("    let r=original!(h);\n    let after=", """    let native_hit = native_hit_receipt::begin(h,cursor,serial);
    let r=original!(h);
    let after="""),
        ("e.result=r;e.phase=AFTER;", """e.result=r;e.phase=AFTER;
    native_hit_receipt::finish(native_hit,&e);"""),
        ("    original!(h,yaw,kind,b,c,d)", """    let result=original!(h,yaw,kind,b,c,d);
    native_hit_receipt::recoil(h,yaw,kind,result);
    result"""),
        ("    forge::install_hook!(base,recoil);", """    forge::install_hook!(base,recoil);
    native_hit_receipt::publish();"""),
    )
    for before, after in patches:
        if source.count(before) != 1:
            raise ValueError(f"FNH1 expected one insertion point: {before}")
        source = source.replace(before, after)
    return source


if __name__ == "__main__":
    target = Path(sys.argv[1])
    target.write_text(apply(target.read_text(encoding="utf-8")), encoding="utf-8")
