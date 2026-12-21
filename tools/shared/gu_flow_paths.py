"""Read-only review of consecutive work and Rust entry paths."""
from collections import defaultdict, deque
import re

TOPIC = re.compile(
    r"(?<![a-z0-9_])(?:M\d+|PAC\d+|0x[0-9a-f]+|[a-z]\w*_\w+)(?![a-z0-9_])"
    r"|(?<![\d:])\d{1,2}[:：]\d{1,3}(?![\d:])"
    r"|(?:宏|macro|动作|槽位?|条件|函数)\s*#?\s*[a-z0-9_]+"
    r"|[a-z_]\w*(?=\s*\()|\d+(?:\.\d+)?%\s*(?:血线|血量|阈值|条件|阶段)?"
    r"|(?:左右|距离|角度|朝向|落地|命中|转身|格挡|血量|蓄能|索敌)(?:条件|门槛|阈值|判定)", re.I | re.ASCII)
WORK = re.compile(r"核|查|研究|分析|追|反推|修|调|补|验证|比对|测试|细化|打磨|确认|定位|梳理|拆解|收窄|逐帧|优化|重算")
SKIP = re.compile(r"^(?:下一步|剩余|后续|计划|待做|目标|用户|回退|历史|暂停)|禁止|不再|停止研究|仅作对照")
ADVANCE = re.compile(r"(?:已|完成|本轮|实际|成功)?(?:接通|接入|贯通|打通|回并|接回|注册到|恢复选招|进入主循环|新增可玩|新增可达|实测通过|现由实际.{1,90}(?:调用|先叫|接管|提交))")
NEGATIVE = re.compile(r"未|还没|没有|无新增|尚缺|待接|拟|计划|样本|夹具|自建|仅编译|隔离验证|模拟|预检")
SPECIAL = re.compile(r"只读|只查|只做评估|仅核对|专项|只研究|只核|仅验证|只修|专门排查|定向修复")


def topics(block):
    found = {}
    for line, text in block:
        if SKIP.search(text.strip()):
            continue
        for part in re.split(r"[；。;！]", text):
            if SKIP.search(part) or not WORK.search(part):
                continue
            for match in TOPIC.finditer(part):
                key = re.sub(r"\s+|#", "", match[0]).lower().replace("：", ":")
                key = re.sub(r"^macro(?=\d)", "宏", key)
                key = re.sub(r"^(?:动作(?=m\d)|函数|条件(?=0x))", "", key)
                if key in {"if", "some", "ok", "none", "fn", "true", "false"}:
                    continue
                start = max(0, match.start() - 42)
                found[key] = [line, part[start:start + 120]]
    return found


def progressed(block):
    for _, text in block:
        if SKIP.search(text.strip()):
            continue
        for part in re.split(r"[，；。;,]", text):
            if ADVANCE.search(part) and not NEGATIVE.search(part) and not re.search("为接入|为打通|尝试接|准备接|无法接|目标|需接|应接|接入失败|接入前|接入条件|如何接|接口定义|要接|可接入", part):
                return True
    return False


def stall(blocks, goal):
    if SPECIAL.search(goal):
        return None
    rounds = []
    seen = set()
    for block in reversed(blocks):
        fingerprint = re.sub(r"\s+", "", "".join(t for _, t in block))
        if fingerprint in seen:
            continue
        seen.add(fingerprint)
        if progressed(block):
            break
        current = topics(block)
        if not current:
            break
        overlap = set(current) if not rounds else common.intersection(current)
        if not overlap:
            break
        common = overlap
        rounds.append(current)
    if len(rounds) >= 2:
        key = sorted(common)[0]
        return key, [row[key] for row in reversed(rounds)]


# Follow simple Rust declarations and direct references. Ambiguous methods are unresolved.
MASK = re.compile(r'//[^\n]*|/\*.*?\*/|r(?P<hash>#+)".*?"(?P=hash)|"(?:\\.|[^"\\])*"|\'[{}]\'', re.S)
DECL = re.compile(r"\b(fn|static)\s+(?:mut\s+)?([a-zA-Z_]\w*)\b(?:[^;{}\[]|\[[^\]]*\])*\{")
CALL = re.compile(
    r"(?:Some|when_ready|register)\s*\(\s*&?(?:\w+::)*(\w+)\s*\)"
    r"|&\s*([A-Z]\w*)\b|\b([a-zA-Z_]\w*)\s*(?=\(|::<)")


def functions(root):
    pending = [root]
    files = set()
    while pending:
        path = pending.pop()
        if path in files or not path.is_file():
            continue
        files.add(path)
        source = path.read_text("utf-8-sig")
        code = MASK.sub(lambda m: re.sub(r"[^\n]", " ", m[0]), source)
        for match in re.finditer(r"\bmod\s+(\w+)\s*;", code):
            base = path.parent if path.stem in ("lib", "mod", "main") else path.with_suffix("")
            for sub in (base / (match[1] + ".rs"), base / match[1] / "mod.rs"):
                if sub.is_file():
                    pending.append(sub)
                    break
        for m in DECL.finditer(code):
            before = code[:m.start()].rstrip()
            if re.search(r"#\s*\[\s*(?:test|cfg\s*\(\s*test\s*\))\s*\]\s*(?:pub\s*)?$", before):
                continue
            level = 1
            for brace in BRACES.finditer(code, m.end()):
                level += 1 if brace[0] == "{" else -1
                if not level:
                    yield path, m[2], code.count("\n", 0, m.start()) + 1, code[m.end():brace.start()], bool(re.search(r"#\s*\[\s*forge::entry\s*\]\s*(?:pub\s*)?$", before))
                    break


BRACES = re.compile("[{}]")


def paths(folder, spec, blocks, findings=None):
    roots = spec.get("sources", ["src/lib.rs", "plugin/src/lib.rs", "source/src/lib.rs",
                                 "content/src/lib.rs", "runtime/src/lib.rs"])
    notes = "\n".join(line for b in blocks[-2:] for _, line in b)
    reports = []
    for source in roots:
        root = (folder / source).resolve()
        if not root.is_relative_to(folder) or not root.is_file():
            if "sources" in spec:
                reports.append(dict(source=source,status="source_unknown",target="",chain=[]))
            continue
        nodes = {}
        files = set()
        names = defaultdict(list)
        queue = deque()
        routes = {}
        for path, name, line, body, entry in functions(root):
            files.add(path)
            node = (path.stem, name, line)
            nodes[node] = body
            names[name].append(node)
            if entry or f"{path.stem}::{name}" in spec.get("entries", []):
                queue.append(node)
                routes[node] = [node]
        while queue:
            node = queue.popleft()
            for call in CALL.finditer(nodes[node]):
                name = next(v for v in call.groups() if v)
                options = names.get(name, [])
                if options:
                    prefix = nodes[node][:call.start()].rstrip()
                    qualifier = re.search(r"(\w+)::$", prefix)
                    if len(options) > 1 and (prefix.endswith(".") or (qualifier and qualifier[1][:1].isupper())):
                        continue
                    if call[1] or call[2]:
                        qualifier = None
                    if qualifier and qualifier[1][0].islower() and qualifier[1] not in ("self","super","crate"):
                        options = [o for o in options if o[0] == qualifier[1]]
                    elif len(options) > 1:
                        options = [o for o in options if o[0] == node[0]]
                if len(options) == 1 and options[0] not in routes:
                    routes[options[0]] = routes[node] + [options[0]]
                    queue.append(options[0])
        if findings is not None and routes:
            from gu_flow_continuity import gates
            for hit in gates(nodes, routes, files):
                findings.append(dict(source=source, **hit))
        watches = dict(spec.get("watch", {}))
        for module, name, _ in nodes:
            if module != "lib" and re.search(r"\b" + re.escape(module) + r"\.rs\b", notes, re.ASCII):
                watches.setdefault(module, module)
        for module, name, _ in nodes:
            mention = r"\b" + re.escape(name) + (r"\b" if "_" in name else r"\s*\(")
            if re.search(mention, notes, re.ASCII) and len(names[name]) == 1:
                target = module + "::" + name
                if target not in watches.values():
                    watches[target] = target
        if not routes:
            reports.append(dict(source=source, status="entry_unknown", target="", chain=[]))
            continue
        if not watches:
            reports.append(dict(source=source, target="", status="no_target", chain=[]))
        for label, target in watches.items():
            module, _, name = target.partition("::")
            matches = [n for n in nodes if n[0] == module and (not name or n[1] == name)]
            chain = min((routes[n] for n in matches if n in routes), key=len, default=[])
            status = "static_path" if chain else "no_static_path" if matches else "target_unknown"
            guards = []
            if chain:
                for caller, callee in zip(chain, chain[1:]):
                    lines = nodes[caller].splitlines()
                    for i, text in enumerate(lines):
                        if re.search(r"\b" + re.escape(callee[1]) + r"\s*\(", text):
                            for j in range(i, min(i + 3, len(lines))):
                                if re.search(r"\bif\b.*\breturn\b", lines[j]):
                                    guards.append(f"{caller[0]}:{caller[2]+j} {lines[j].strip()[:150]}")
            reports.append(dict(source=source, target=target, guards=guards, label=label, status=status, configured=label in spec.get("watch", {}),
                                chain=[f"{m}::{f}:{line}" for m, f, line in chain],
                                lines=[n[2] for n in matches[:3]]))
    return reports
