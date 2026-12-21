"""Detect inactive Rust gates and compare distinct progress updates."""
import hashlib
import json
import os
import re
from tempfile import NamedTemporaryFile

from gu_flow_paths import MASK, progressed

CONSTANT = re.compile(r"\b(?:const|static)\s+([A-Z][A-Z_0-9]*)\s*:[^;=]+=\s*(None|false|true)\s*;")
BLOCKED = re.compile(r"卡在|卡点|阻塞|缺少|没有新增|未新增|未接|未启用|仍缺|受阻|仍无|等待|尚缺|待提供|无进展|还缺|没进展")
DELTA = re.compile(r"已(?:消费|接管|提交|修改|实现|修复|新增|生成|接好|切换|验证|补齐|编译|构建)|落盘|更换|新增.{1,9}能力|回读通过|改为|已定位到")
WAIT = re.compile(r"用户(?:要求|明确)(?:暂停|等待)|移交完成|已暂停|已取消|全部完成")


def gates(nodes, routes, files):
    """Report guard sites, not whole functions as unreachable."""
    definitions = {}
    for path in files:
        src = MASK.sub(lambda m: re.sub(r"[^\n]", " ", m[0]), path.read_text("utf-8-sig"))
        for m in CONSTANT.finditer(src):
            definitions.setdefault((path.stem, m[1]), []).append(
                (m[2], src.count("\n", 0, m.start()) + 1))
    hits = []
    for node, chain in routes.items():
        module, fn, line = node
        body = nodes[node]
        if re.fullmatch(r"\s*(?:return\s+)?(?:None|false|todo!\(\)|unimplemented!\(\)|unreachable!\(\)|(?:\w+::)+(?:Unavailable|Unsupported))?\s*;?\s*", body):
            if body.strip() or re.search(r"tick|update|handle|process|dispatch|submit", fn, re.I):
                hits.append(dict(site=f"{module}::{fn}:{line}", reason="函数体为空或固定返回", expression=body.strip()[:100]))
        for match in re.finditer(r"\b(?:(\w+)::)?([A-Z][A-Z_0-9]*)\b", body):
            token = match[2]
            choices = definitions.get((match[1] or module, token), [])
            if len(choices) != 1:
                continue
            value, defined = choices[0]
            left = body[max(0, match.start()-100):match.start()]
            right = body[match.end():match.end()+110]
            optional = value == "None" and (
                (re.search(r"let\s+Some\s*\([^)]*\)\s*=\s*$", left) and
                 re.match(r"\s*else\s*\{\s*return\b", right))
                or re.match(r"\s*\?", right)
                or re.match(r"\s*\.is_none\(\)\s*\{\s*return\b", right))
            boolean = value in ("true", "false") and re.search(
                r"\bif\s*" + ("!" if value == "false" else "") + r"\s*$", left
            ) and re.match(r"\s*\{\s*return\b", right)
            if optional or boolean:
                hits.append(dict(site=f"{module}::{fn}:{line + body.count(chr(10), 0, match.start())}",
                                 reason="固定值触发提前退出", expression=f"{match[1] or module}::{token}={value} L{defined}"))
    return hits


def reports_only(blocks):
    evidence = []
    for block in reversed(blocks[-3:]):
        work = [(n, t) for n, t in block if not t.startswith(("下一步", "计划", "建议", "目标", "后续"))]
        if len(work) > 1 and work[0][0] != 0 and not BLOCKED.search(work[0][1]):
            work = work[1:]
        text = " ".join(t for _, t in work)
        if WAIT.search(text) or progressed(work) or DELTA.search(re.sub(r"(?:无|未|没有)新增.{0,8}能力", "", text)):
            break
        gap = next(((n, t[:130]) for n, t in work if BLOCKED.search(t)), None)
        if not gap:
            break
        evidence.append(gap)
    return list(reversed(evidence)) if len(evidence) >= 2 else []


def snapshot(folder, spec, blocks, key, goal, cache):
    # Only the scheduled single writer persists metadata. No polling-time increments.
    cache.mkdir(parents=True, exist_ok=True)
    filename = cache / (hashlib.sha256(key.encode()).hexdigest() + ".json")
    old = json.loads(filename.read_text("utf8")) if filename.exists() else {}
    roots = spec.get("sources", ["src/lib.rs", "plugin/src/lib.rs", "source/src/lib.rs",
                                 "content/src/lib.rs", "runtime/src/lib.rs"])
    sources = set()
    for relative in roots:
        base = (folder / relative).resolve().parent
        if base.is_relative_to(folder) and base.is_dir():
            sources.update(base.rglob("*.rs"))
            sources.update(base.rglob("*.json"))
            sources.update(base.parent.glob("Cargo.toml"))
            sources.update(base.parent.glob("build.rs"))
    sources.update(folder.glob("*.rs"))
    sources.update(folder.glob("*.py"))
    digest = hashlib.sha256()
    for path in sorted(sources):
        digest.update(str(path.relative_to(folder)).encode())
        digest.update(hashlib.sha256(path.read_bytes()).digest())
    code = digest.hexdigest()
    notes = hashlib.sha256(json.dumps(blocks, ensure_ascii=False).encode()).hexdigest()
    same = old.get("goal") == goal and old.get("code") == code
    changed = old.get("notes") != notes
    count = (old.get("only_notes", 0) + int(changed)) if sources and same else 0
    record = dict(goal=goal, code=code, notes=notes, only_notes=count)
    if old != record:
        with NamedTemporaryFile("w", dir=cache, delete=False, encoding="utf8") as tmp:
            json.dump(record, tmp)
        os.replace(tmp.name, filename)
    return dict(changed=old != record, only_notes=count, files=len(sources))


# A batch result belongs to the active writer. The independent timer only observes.
NEXT_ITEM = re.compile(r"^(?:[•\-*]\s*)?(A|B|C|D|E|下一步|下一项|可直接开发|共用缺口|待手测|待外部输入|可继续)(?:类)?\s*[：:]\s*(.+)$")
HOLD_ITEM = re.compile(r"^(?:待|等|若|收到|取得|拿到|需先|依赖|暂无|无可|有真实输入后|没有|尚缺|已完成|仅剩|不再|先不|暂停)|(?:到位|提供|齐备|交付|满足|授权|确认|实测)后|^无$")


# External dependencies need a scoped lookup before they can block development.
ORIGINAL = re.compile(r"原版|原作|同版|原态|原表|原开战|原状态|原始|原回调|原动作|原反应|切表|槽位|0x[0-9a-f]+", re.I)
SOURCE = re.compile(r"原版|原作|同版|原态|原表|原开战|原状态|原始|原回调|原动作|原反应|回执|绑定|切表|判定窗口|槽位|触发条件|0x[0-9a-f]+", re.I)
MISSING = re.compile(r"缺|待|没有|尚无|未(?:明|查|确认|核|知|证明|找到)|仍无|不明")
MANUAL = re.compile(r"用户手测|手测|真机实测|集中测试|实机反馈")
NO_TEST = re.compile(r"^(?:暂无|没有|无可|不可|尚无|未到|不能|无需|不具备|未形成|暂不)")
NO_ITEM = re.compile(r"^(?:无|暂无|没有|无缺项|无外部依赖|无待测项|已解决|已完成)[。！.]?$")
LOOKUP = "先复用同版已有证据，定向查原表、动作/事件绑定、工具入口及真实生产端；核对触发→提交→消费，查实后接入并回读。"


def lookup_record(text, folder=None):
    """Classify one condition. A file reference establishes traceability, not truth."""
    fields = {}
    for part in re.split(r"[|｜]", text)[1:]:
        m = re.fullmatch(r"\s*(已查|结果|证据|恢复)\s*[=：:]\s*(.+?)\s*", part)
        if m and not re.fullmatch(r"(?:无|略|未知|未查|待查|待定|同上|待补|暂无|未执行|未运行|[-?？]+)[。.]?", m[2]):
            fields[m[1]] = m[2]
    if not fields or re.search(r"未执行|未运行|尚未查|还没查|计划查|仅查帮助|仅看帮助", fields.get("已查", "") + fields.get("结果", "")):
        return "unverified", fields
    if re.search(r"执行失败|工具报错|构建失败|解析失败|超时|路径错误|运行失败", fields.get("结果", "")):
        return "tool_error", fields
    if len(fields) != 4 or folder is None:
        return "verify_record", fields
    from pathlib import Path
    ref = re.sub(r"(?:#L|:)\d+(?:-L?\d+)?$", "", fields["证据"].rstrip("。").strip("「」" + chr(96)))
    if ref.startswith(("//", "\\\\")):
        return "verify_record", fields
    try:
        p = folder / Path(ref)
        if p.is_file() and p.stat().st_size:
            return "documented", fields
    except (OSError, ValueError):
        pass
    return "verify_record", fields


def next_batch(blocks, folder=None):
    if not blocks:
        return dict(state="review", reason="缺本轮记录，核对当前授权和调用")
    latest = blocks[-1]
    header = latest[0][1]
    if any(re.search(r"用户(?:要求|明确)(?:暂停|等待)|(?<!未)(?:已暂停|已取消|已移交|停止开发|项目完成|全部完成)|^(?:项目状态|状态)[：:]\s*(?:暂停|移交|取消|已完成)$", t)
           for _, t in latest if t == header or t.startswith(("项目状态", "状态"))):
        return dict(state="skip", reason=header[:120])
    ready, waiting, queries = [], [], []
    for line, text in latest:
        for part in re.split(r"[；;。]\s*(?=(?:[A-E]|下一步|下一项)[：:])", text):
            m = NEXT_ITEM.match(part.strip())
            if not m:
                if SOURCE.search(part) and MISSING.search(part) and not re.search(r"用户(?:要求|明确)(?:暂停|等待)|待用户授权", part):
                    queries.append((line, part, False, "unverified"))
                continue
            kind, action = m.groups()
            if kind == "E" or NO_ITEM.fullmatch(action):
                continue
            entry = dict(kind=kind, line=line, action=action[:240])
            if kind in ("D", "待手测"):
                if not NO_TEST.search(action) and not re.search(r"暂无.*候选|无待测|不可.*手测|尚未形成.*包", action):
                    waiting.append(dict(entry, status="wait_test"))
                continue
            external = kind in ("C", "待外部输入")
            held = HOLD_ITEM.search(action) or re.match(r"^(?:缺|仍缺|尚无|未找到|还缺|仍无)", action)
            if external or held:
                lookup, proof = lookup_record(action, folder)
                if lookup == "documented":
                    waiting.append(dict(entry, status="wait_input", lookup=lookup, evidence=proof))
                elif MANUAL.search(action) and not NO_TEST.search(action) and not ORIGINAL.search(action) and not re.search(r"动作绑定|专属反应", action):
                    waiting.append(dict(entry, status="wait_test"))
                elif external and re.search(r"(?:待|等|需|缺|申请)(?:待|要)?(?:用户|团队|管理员)?(?:明确)?(?:授权|审批|权限|许可|批准)|用户决定|用户指定暂停", action):
                    waiting.append(dict(entry, status="wait_input"))
                elif external or (SOURCE.search(action) and not NO_TEST.search(action)):
                    queries.append((line, action, True, lookup))
            else:
                if kind in ("下一步", "下一项"):
                    entry["kind"] = "核实后执行"
                ready.append(entry)
    # Prefer explicit C entries over narrative hints. A hand test never blocks a source lookup.
    for line, action, labeled, lookup in queries:
        if not labeled and (ready or any(q[2] for q in queries)):
            continue
        original = ORIGINAL.search(action)
        task = LOOKUP if original else "核对本地工具、SDK 与实际写入方，查明缺失输入的来源和消费者，能补则接通并回读。"
        if lookup == "verify_record":
            task = "先定位本项已有命令、输入及结果，补可核验引用；只查未覆盖的部分。"
        elif lookup == "tool_error":
            task = "先定位工具失败原因，核对参数和可用入口；执行错误不能证明缺输入。"
        ready.append(dict(kind="查证原条件" if original else "查证接口", lookup=lookup, line=line, source=action[:240],
                          action=task + " 本项：" + re.split(r"[|｜]", action)[0][:165]))
    if ready:
        ready.sort(key=lambda row: (row["kind"] == "核实后执行", row["kind"].startswith("查证")))
        state = "check" if ready[0]["kind"] == "核实后执行" else "continue"
        return dict(state=state, status="partial" if waiting or any(r["kind"].startswith("查证") for r in ready) else state,
                    next=ready[0], remaining=ready[1:], waiting=waiting)
    if waiting:
        state = "wait_input" if any(w["status"] == "wait_input" for w in waiting) else "wait_test"
        return dict(state=state, waiting=waiting, reason="仅挂起列出的依赖，输入变化时重查")
    return dict(state="review", waiting=[], reason="核实独立可做项；无待测包和已完成记录不能代替查证")


def order_batch(rows):
    chosen = None
    for state in ("continue", "check"):
        chosen = next((r for r in rows if r["dispatch"]["state"] == state), None)
        if chosen:
            break
    for row in rows:
        row["dispatch"]["selected"] = row is chosen
        row["dispatch"]["next_project"] = chosen["project"] if chosen else None
