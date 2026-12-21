"""Advisory review of recent GU development notes. No release or install gate."""
import argparse
from contextlib import nullcontext
import json
import os
from pathlib import Path
import re
import sys
import tomllib

HOME = Path(__file__).resolve().parent
ROOT = HOME.parent
SCOPE = re.compile(r"用户(?:明确)?(?:指定|要求|指示)|本轮目标|当前目标|本次目标|当前主线|优先完成|先做本体")
CORE = re.compile(r"本体|战斗循环|主线|完整战斗|整套AI|自然选招|首轮命中|转阶段|恢复选招|交付整套", re.I)
GAP = re.compile(r"(?:本体|选招|战斗|出生|命中|转阶段|恢复|调用方|主线|结算|注册|接入|调度).{0,20}(?:未通|未接|尚缺|未完成|未闭合|没接|仍缺|中断|阻塞|卡住|缺失|停招|未绑定)|(?:卡在|断点[：:]|仍缺|未接通|未贯通).{0,18}(?:本体|选招|转阶段|入口|命中|战斗|恢复|调用方|结算|调度)")
DETAILS = {
    "战区": r"地图|古塔|战区|全图|门表|前室|营地|场景|小地图|地形美术",
    "画面": r"灯光|光照|雾效|特效|材质|音画|粒子|贴图|着色|镜头|颜色|外观|图标",
    "声音": r"音效|音量|混音|尾音|音色|背景音乐|BGM",
    "微调": r"抠细节|微调|精修|润色|像素|排版|边距|字体|文案|命名整理|逐帧打磨",
}
ACTION = re.compile(r"刚完成|实际改动|已(?:做|改|补|完成|生成|转换|新增)|本轮(?:只|主要)|新增|扩展|转换|修正|修复|整理|优化|调整|制作|修改|继续|反复|打磨|微调|细化|逐帧|反查|核对|重新|重做|拆分|构建|封包|研究|导出|校正|单独|只做|精修")
NEG = re.compile(r"暂缓|暂停|不再|未改|没改|不改|不做|不动|搁置|冻结|暂不|停止|禁止|已排除|仅保留|无需|以后再|先不|不继续|待手测|未验证|待确认|未启动|不涉及|未触碰|仅复用")
DEPEND = re.compile(r"(?:为了解决|用于修复|直接影响|为恢复|为解锁|为接通|直接阻塞|依赖于|必须先|缺少.{1,12}导致).{0,32}(?:命中|选招|出生|索敌|开场|加载|落点|碰撞|结算|注册|受击|转阶段|判定)|(?:命中|选招|出生|索敌|开场|加载|落点|碰撞|结算|注册|受击|转阶段|判定).{0,18}(?:依赖|必须|被阻塞|需要先)")
PROGRESS = re.compile(r"已(?:经)?(?:接通|贯通|接入|合入|并入|回并|消除断点|解除阻塞)|(?:恢复|修复|接通|接入|贯通).{0,12}(?:自然选招|命中|战斗循环|转阶段|真实调用|结算|出生)|新增可达行为[：:].{2,}")
RESEARCH = re.compile(r"重复研究|重复核对|再次研究|再查|重查|反复研究|继续研究|反查|重新分析|反复核对|重复分析|继续追查|反复验证|逐帧研究|继续逆向|重新逆向|重新核对")
SPLIT = re.compile(r"每招.{0,8}(?:单独|独立|一版)|每小步.{0,8}(?:一版|复制)|逐招.{0,8}(?:出版本|封包|发布)|(?:新建|复制|再建|另建|新增).{0,10}(?:完整副本|整包|独立候选|完整候选|独立工程)")
ISOLATED = re.compile(r"独立样本|独立脚本|独立模块|隔离样本|独立运行件|独立执行体|只编译|仅离线|未回并|未合并|未接入主线|无调用方|未接入综合")
CONFLICT = re.compile(r"全部接入|整套已完成|全部完成|完整交付|全阶段完成|已全部打通")
FUTURE = re.compile(r"^(?:下一步|待做|计划|建议|后续|剩余|风险|待手测|回退|历史记录|已暂停|用户要求|当前目标|本轮目标)")


def profiles():
    cfg = tomllib.loads((HOME / "flow.toml").read_text(encoding="utf-8-sig"))
    specs = dict(cfg.get("projects", {}))
    for folder in sorted(ROOT.iterdir()):
        if not folder.is_dir():
            continue
        local = folder / "gu-flow.toml"
        if local.is_file():
            for key, spec in tomllib.loads(local.read_text(encoding="utf-8-sig"))["projects"].items():
                if key in specs:
                    raise ValueError(f"重复工程标识 {key}")
                specs[key] = dict(spec, project=folder.name)
        if (folder/"当前进度.md").is_file() and not any(
                s.get("project", k) == folder.name for k, s in specs.items()):
            specs[folder.name] = {}
    return specs


def sections(text, spec):
    # Keep relative order and line numbers. Don't treat code, templates or future plans as work.
    history, block, fenced = [], [], False
    for lineno, line in enumerate(text.splitlines(), 1):
        if line.lstrip().startswith(('\x60\x60\x60', "~~~")):
            fenced = not fenced
            continue
        if fenced or line.lstrip().startswith((">", "|", "GU复核 ", "GU交付 ")):
            continue
        title = re.match(r"^#{2,}\s+(.+)", line)
        if title and block and not re.match(r"刚完成|剩余|下一步|待做|当前目标|本轮目标|本次变更|静态回读", title[1]):
            history.append(block)
            block = []
        clean = line.strip(" #-*•\t").replace("**", "")
        if clean:
            block.append((lineno, clean))
    if block:
        history.append(block)
    if spec.get("variant"):
        history = [b for b in history if re.search(spec["variant"], b[0][1])
                   or (spec.get("shared") and re.search(spec["shared"], b[0][1]))]
    return history[-6:]


def categories(text):
    return {k for k, pattern in DETAILS.items() if re.search(pattern, text, re.I)}


def summarize(block):
    result = {"start": block[0][0], "details": {}, "aim": "", "gap": None}
    future = False
    for n, line in block:
        if line in ("下一步做什么", "剩余待做", "待手测", "下一步"):
            future = True
        if line.startswith(("刚完成", "本轮完成", "实际改动")):
            future = False
        match = SCOPE.search(line)
        if match:
            result["aim"] = re.split(r"[。；;]", line[match.start():], 1)[0][:180]
        for clause in re.split(r"[。；;！]", line):
            clause = clause.strip()
            if not clause:
                continue
            hint = [n, clause[:110]]
            if GAP.search(clause):
                result["gap"] = hint
            if future or FUTURE.search(clause) or NEG.search(clause):
                continue
            if DEPEND.search(clause):
                result["dependency"] = hint
            if PROGRESS.search(clause) and not re.search(r"未接通|未接入|没有新增|尚未|无新增", clause):
                result["progress"] = hint
            if ACTION.search(clause):
                for kind in categories(clause):
                    result["details"].setdefault(kind, hint)
            for key, rx in (("research", RESEARCH), ("split", SPLIT),
                            ("isolated", ISOLATED), ("claim", CONFLICT)):
                if rx.search(clause):
                    result[key] = hint
    return result


MACROS = re.compile(r"(?:宏|macro|接(?=\d+、\d+[^。]{0,20}(?:转向|转身|派生)))\s*#?\s*(\d+(?:\s*[、,，/]\s*\d+)*)", re.I)
PATCH = re.compile(r"修|补|调整|改为|改成|转身|转向|接招|接入|后继|出招|派生|重抽|分支|选招|手写|边界")
NEXT_MACRO = re.compile(r"(?:下一(?:步|处|个|轮)|接下来|继续(?:核|修|补)|剩余|再补).{0,16}?(?:宏|macro)\s*#?\s*\d+", re.I)
REWRITE = re.compile(r"(?:手写|自行实现|另写|另建|重写|自建|重做|重新实现|新增第二套|重复开发|再写|自制|硬编码|写死).{0,14}(?:选招|权重|概率表|派生|决策|(?:宏|动作|执行|逐宏|按宏编号)?分发|宏分支|行为编译器|转换器|提取器|解析器|工具)|(?:逐宏|每个宏|按宏编号|按宏号).{0,9}(?:手写|硬编码|单独实现|单独补|写死|逐个补|写分发|新增分支|补分支|修补)")
SHARED = re.compile(r"(?:接通|接入|复用|扩展|修复|补齐|改用|调用|生成).{0,14}(?:统一|通用|共用|共享|批量|原作选表|原版选表|原始描述符|行为编译器|original_selector|Extensions::behavior)")
SKIP_METHOD = re.compile(r"已停|复盘|历史遗留|旧实现|原先|曾经|禁止|严禁|不得|不要|停止|放弃|无需|不再(?:逐宏|手写|重写|另写)|未(?:重写|另写|手写)|没有(?:重写|另写|手写)|已移除|已删除|已停用|已撤销|不允许|避免|仅举例|风险提示")
SAMPLE = re.compile(r"抽样|抽查|样本|举例|仅验证|只核对|静态核对|回归验证|对照验证|批量生成|用户指定|专属回调|独有回调|手测反馈|实测故障")


def method_notes(block):
    patches, plan, shared, duplicate = {}, None, None, None
    for n, line in block:
        for part in re.split(r"[。；;！]", line):
            if SKIP_METHOD.search(part) or SCOPE.match(part) or re.search(r"逐宏修补已停|已停止逐宏|仅复盘", line):
                continue
            for clause in re.split(r"[，,](?!\s*\d)", part):
                match = REWRITE.search(clause)
                if match and not re.search(r"现有|仍有|留有|保留有|停用|移除|淘汰|替换掉", clause[:match.start()]) and not re.search(r"不|未|没有|拒绝|排除|撤掉|清理", clause[:match.start()]):
                    duplicate = [n, clause[:120]]
            if SHARED.search(part) and not FUTURE.search(part) and not re.search(r"未接入|尚未|计划|准备|无法", part):
                shared = [n, part[:120]]
            if SAMPLE.search(part) or DEPEND.search(part):
                continue
            nxt = NEXT_MACRO.search(part)
            if nxt:
                plan = [n, part[nxt.start():][:110]]
                part = part[:nxt.start()]
            if FUTURE.search(part) or not PATCH.search(part):
                continue
            for m in MACROS.finditer(part):
                for num in re.findall(r"\d+", m[1]):
                    patches[num] = [n, part[max(0,m.start()-15):m.end()+55]]
    return patches, plan, shared, duplicate


def check_method(blocks, aim, flag):
    if re.search(r"仅核对|只读|只做评估|只查|只整理|仅验证|只核对", aim):
        return
    patches, plan, shared, duplicate = method_notes(blocks[-1])
    if duplicate:
        flag("疑似重复实现已有决策或工具", "立即对照已有入口与实际调用。确认重复就停止扩写，保留成果，接回原作和现有工具，仅补缺失适配。", duplicate)
    if shared or re.search(r"(?:专项|指定|只修|只改|仅修|只补|只核对|修复|排查).{0,10}(?:宏|macro)\s*\d+", aim, re.I):
        return
    previous = {}
    if len(blocks)>1:
        prior, _, common, _ = method_notes(blocks[-2])
        if not common:
            previous = {k:v for k,v in prior.items() if k not in patches}
    if (patches and previous) or (plan and (patches or previous)) or len(patches)>=3:
        evidence = []
        for item in [*previous.values(), *patches.values()]:
            if item not in evidence:
                evidence.append(item)
        flag("疑似逐宏施工，先核对是否共用同一实现", "先停下一宏，查看实际改动。若是逐号补同类分支，立即改为复用源规则，按缺失机制一次适配所有同类宏，核对真实调用与恢复。抽样、专属回调或直接阻塞只处理必要差异。", *evidence[-3:], plan)


def review(key, spec, goal="", activity="", cache=None, build_chain=False):
    folder = (ROOT / spec.get("project", key)).resolve()
    if folder.parent != ROOT:
        raise ValueError("须指定 GU 一级工程")
    path = folder / "当前进度.md"
    out = dict(project=key, file=str(path), signals=[], gates=[], review_now=False)
    def flag(reason, advice, *items):
        out["review_now"] = True
        out["signals"].append(dict(reason=reason, advice=advice,
                                   evidence=[v for v in items if v]))

    from gu_flow_build import FILE, review_build_chain
    if build_chain or spec.get("build_chain") or (folder / FILE).is_file():
        out["build_chain"] = check = review_build_chain(folder)
        for field, label, success in [
            ("team", "团队工具调用", "recorded"),
            ("generate", "物种生成物", "recorded"),
            ("formal", "正式构建消费", "consumed"),
        ]:
            row = check[field]
            if row["state"] != success:
                flag(f"{label}待核：{row.get('detail', row['state'])}",
                     "用已有调用日志及正式依赖定位断点。按机制推进可接路径，宏和动作作为抽样验收。")
    from gu_flow_continuity import next_batch
    blocks = sections(path.read_text(encoding="utf-8-sig"), spec) if path.is_file() else []
    history = [b for b in blocks if not spec.get("variant") or re.search(spec["variant"], b[0][1])]
    if activity.strip() and next_batch(history, folder)["state"] != "skip":
        history.append([(0, t.strip()) for t in activity.splitlines() if t.strip()])
    out["dispatch"] = next_batch(history, folder)
    if not path.is_file() and not activity:
        return dict(out, note="没有可读取的进度记录，不判断")
    if activity.strip() and not (blocks and any(activity.strip() in line for _, line in blocks[-1])):
        blocks.append([(0, activity.strip())])
        out["activity_source"] = "L0 为本轮传入的工作摘要"
    recent = [summarize(b) for b in blocks]
    if not recent:
        return dict(out, note="缺少本变体近期记录，不判断")
    current = recent[-1]
    out["sections"] = [r["start"] for r in recent]
    aim = goal or next((r["aim"] for r in reversed(recent) if r["aim"]), "")
    out["goal"] = aim
    gap = None
    for r in reversed(recent):
        if r["gap"]:
            gap = r["gap"]
            break
        if r.get("progress"):
            break
    allowed = categories(re.sub(r"(?:暂停|暂不|不做|放下|先不|搁置)[^，。；,]*", "", aim))

    def streak(kind):
        refs = []
        for r in reversed(recent[-3:]):
            if r.get("progress") or not r.get(kind):
                break
            refs.append(r[kind])
        return refs

    from gu_flow_paths import paths, stall, SPECIAL
    try:
        out["paths"] = paths(folder, spec, blocks, out["gates"])
    except (OSError, UnicodeError) as error:
        out["paths"] = []
        out["path_error"] = str(error)
    from gu_flow_continuity import reports_only, snapshot, WAIT
    stalled = stall(blocks, aim)
    if cache is not None:
        try:
            out["poll"] = snapshot(folder, spec, blocks, key, goal, cache)
        except (OSError, ValueError) as exc:
            out["poll_error"] = str(exc)
    if not SPECIAL.search(aim) and not WAIT.search(aim):
        refs = reports_only(blocks)
        if refs:
            flag("连续记录仅见阻塞，核查可执行工作", "核对实际改动。当前开发者优先处理可直接接入项或共用缺口，缺外部输入只挂起对应分支。", *refs)
        if out.get("poll", {}).get("only_notes", 0) >= 2:
            flag("连续两次进度变更，监测源码未变", "先看其他目录、数据和新证据。若只是重复汇报，立即执行授权内下一项。")
        for hit in out["gates"]:
            flag(f"{hit['reason']} {hit['site']} {hit['expression']}",
                 f"核对 {hit['source']} 的实际构建及提供方。保留必要保护条件，优先接通真实来源或继续独立工作。")

    if not out["paths"]:
        out["path_note"] = "未定位 Rust 入口，需按工程配置 sources 或人工核对"
    if stalled:
        topic, refs = stalled
        flag(f"连续{len(refs)}轮聚焦 {topic}，未见接入进展",
             "立即复盘实际进展。新证据能改变实现时继续，确认重复后停止局部调整，保留成果，先接回最早缺失的调用或共用适配，再查结束与恢复。", *refs)
    for route in out["paths"]:
        if route["status"] != "no_static_path" or SPECIAL.search(aim):
            continue
        if not (route.get("configured") or stalled or current.get("claim")):
            continue
        target = route["target"]
        flag(f"未追到入口至 {target} 的静态调用",
             f"从 {route['source']} 核注册、回调和分支条件，目标定义行 {route['lines']}。确认缺接后先接通消费者。动态派发需另核绑定。")
    check_method(blocks, aim, flag)
    if current.get("claim") and (current["gap"] or current.get("isolated")):
        flag("完成声明与未接入记录并存", "核对同一变体的正常调用和未回并项，分别说明实际范围。",
             current["claim"], current["gap"] or current["isolated"])
    if current.get("progress") or (allowed and not CORE.search(aim)) or re.search(r"仅核对|只读|只做评估|只查|只整理", aim):
        return out
    detail = {k:v for k,v in current["details"].items() if k not in allowed}
    if detail and not current.get("dependency") and (CORE.search(aim) or gap or (len(recent)>1 and set(detail) & recent[-2]["details"].keys() and not aim)):
        kind = next(iter(detail))
        earlier = recent[-2]["details"].get(kind) if len(recent)>1 else None
        if gap or earlier or (goal and CORE.search(goal)):
            flag(f"请核对当前目标，近期工作集中在{kind}", "先确认是否为用户专项或直接依赖。若无关，暂停细节，回到最早的正常调用断点。",
                 gap, earlier, detail[kind])
    for kind, reason, advice in [
        ("research", "连续追查，未见新的接入记录", "说清哪项未知会改变实现，已有依据足够时回到调用方。"),
        ("split", "连续拆分候选或另开副本", "核对是否为用户要求或回退基线，其余改动回到同一当前候选。"),
        ("isolated", "连续独立验证，未见回并", "先找真实调用者和恢复路径，合并同类工作后再扩展。")]:
        refs = streak(kind)
        if len(refs) >= 2 and not current.get("dependency") and not re.search(r"只读|仅研究|只研究|专项研究|备份|仅验证|只核对", aim):
            flag(reason, advice, *refs)
    return out


def run(keys=None, *, delivery=False, as_json=False, goal="", activity="", tick=False, build_chain=False):
    specs = profiles()
    if activity and (not keys or len(keys)!=1):
        raise SystemExit("--activity 须指定单个项目")
    keys = keys or list(specs)
    workshop = Path(os.environ.get("GU_WORKSHOP", ROOT.parent / "MHF cn/equipment_workshop"))
    monitor = nullcontext()
    if (workshop/"tool_activity.py").is_file():
        sys.path.insert(0, str(workshop))
        from tool_activity import job
        monitor = job("gu_flow", "GU 开发方向复核", len(keys),
                       caller=os.environ.get("WORKSHOP_CALLER", "local"))
    result = []
    with monitor as progress:
        for i, key in enumerate(keys, 1):
            if key not in specs:
                raise SystemExit(f"未识别项目 {key}，可选 {', '.join(specs)}")
            cache = workshop / "cache/gu_flow" if tick else None
            result.append(review(key, specs[key], goal, activity, cache, build_chain))
            if progress:
                progress.update(done=i)
    from gu_flow_continuity import order_batch
    order_batch(result)
    if as_json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
    else:
        print("GU 开发方向提示 · " + ("收尾" if delivery else "开工"))
        if delivery and not any(r["dispatch"]["selected"] for r in result):
            print("  无明确下一项，核对 review 和其他授权工作，跳过已确认的等待项。")
        for item in result:
            if "dispatch" in item:
                dispatch = item["dispatch"]
                if delivery or dispatch.get("next", {}).get("kind") in ("查证原条件", "查证接口"):
                    print("  调度", item["project"], dispatch.get("status", dispatch["state"]))
                if dispatch["selected"]:
                    print("  本批下一项", item["project"], dispatch["state"],
                          dispatch.get("next", {}).get("action", dispatch.get("reason")))
            if chain := item.get("build_chain"):
                print("  构建证据", item["project"], "团队", chain["team"]["state"],
                      "生成", chain["generate"]["state"], "正式", chain["formal"]["state"])
            if len(keys)==1:
                for route in item.get("paths", []):
                    print("  静态路径", route["source"], route["target"], route["status"], " → ".join(route["chain"]))
                    for guard in route.get("guards", []):
                        print("    核对分支", guard)
                if item.get("path_note"):
                    print("  ", item["path_note"])
                if item.get("path_error"):
                    print("  源码检查失败", item["path_error"])
            if not item["signals"]:
                if len(keys)==1 or delivery:
                    print(item["project"], item.get("note", "近期记录未发现明显偏离线索"))
                continue
            print(item["project"], item["file"])
            for issue in item["signals"]:
                print("  留意", issue["reason"])
                for n, text in issue["evidence"]:
                    print(f"  L{n} {text}" if n else f"  本轮 {text}")
                print("  建议", issue["advice"])
        print(f"查看 {len(result)} 项，{sum(bool(i['signals']) for i in result)} 项建议复核。仅供判断工作方向。")
    return 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("keys", nargs="*")
    parser.add_argument("--activity", default="")
    parser.add_argument("--goal", default="")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--deliver", action="store_true")
    parser.add_argument("--build-chain", action="store_true", help="核对行为工具调用和正式构建消费证据")
    args = parser.parse_args()
    raise SystemExit(run(args.keys, delivery=args.deliver, as_json=args.json, goal=args.goal, activity=args.activity, build_chain=args.build_chain))
