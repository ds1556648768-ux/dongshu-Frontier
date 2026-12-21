"""Check recorded invocations and Cargo build inputs without running either."""
import hashlib
import re
import tomllib

TOKEN = re.compile(r"(?:\\[ \t]|[^\s])+")
FILE = "gu-build-chain.toml"


def present(path):
    return path.is_file() and path.stat().st_size > 0


def tokens(text, cwd):
    return {(cwd / re.sub(r"\\([ \t])", r"\1", part)).resolve()
            for part in TOKEN.findall(text)}


def dependencies(dep_info, artifact, cwd):
    """Read the prerequisite list for the selected artifact, not adjacent rules."""
    for line in re.sub(r"\\\r?\n", " ", dep_info.read_text(encoding="utf-8-sig")).splitlines():
        entry = re.split(r":(?=\s)", line, maxsplit=1)
        if len(entry) == 2 and artifact in tokens(entry[0], cwd):
            return tokens(entry[1], cwd)
    return None


def invocation(folder, section, artifact=None):
    # The same log must record the actual command and a success marker from
    # that invocation. A README command or an exit-zero sentence elsewhere is insufficient.
    command = section.get("command")
    log_name = section.get("log")
    success = section.get("success")
    if not all(isinstance(x, str) and x.strip() for x in (command, log_name, success)):
        return {"state": "unverified", "detail": "缺实际命令、对应日志或成功回执"}
    log = folder / log_name
    if not present(log):
        return {"state": "unverified", "detail": "找不到对应命令日志", "log": str(log)}
    seen_command = False
    with log.open(encoding="utf-8-sig", errors="replace") as stream:
        for line in stream:
            if command in line:
                seen_command = True
            if seen_command and success in line:
                if artifact is None or artifact in line.lower():
                    return {"state": "recorded", "log": str(log), "command": command}
                for rest in stream:
                    if artifact in rest.lower():
                        return {"state": "recorded", "log": str(log), "command": command}
                return {"state": "unverified", "detail": "正式构建日志未记录当前产物的 SHA-256",
                        "log": str(log)}
    return {"state": "unverified", "detail": "未在同一日志读到命令后的成功回执", "log": str(log)}


def review_build_chain(folder):
    evidence = folder / FILE
    result = {"evidence": str(evidence), "team": {"state": "unverified"}, "generate": {"state": "unverified"},
              "formal": {"state": "unverified"}}
    if not evidence.is_file():
        result["team"]["detail"] = "缺团队入口实际调用记录"
        result["generate"]["detail"] = "未提供现有团队调用和生成物的证据路径"
        result["formal"]["detail"] = "未提供正式构建的产物及依赖回读路径"
        return result
    try:
        cfg = tomllib.loads(evidence.read_text(encoding="utf-8-sig"))
        team, generate, formal = (cfg.get(k, {}) for k in ("team", "generate", "formal"))
        if not all(isinstance(k, dict) for k in (team, generate, formal)):
            raise ValueError("team、generate 和 formal 须为表")
        result["team"] = invocation(folder, team)
        result["generate"] = invocation(folder, generate)
        names = generate.get("outputs", [])
        if not isinstance(names, list) or any(not isinstance(x, str) or not x.strip() for x in names):
            raise ValueError("generate.outputs 须为文件路径列表")
        outputs = [(folder / name).resolve() for name in names]
        missing = [str(p) for p in outputs if not present(p)]
        result["generate"].update(outputs=names)
        if not outputs or missing:
            result["generate"].update(state="no_output", detail="生成物路径为空、缺失或为零字节", missing=missing)
        names = [formal.get(k) for k in ("artifact", "dep_info", "cwd")]
        if not all(isinstance(x, str) and x.strip() for x in names):
            result["formal"].update(state="unverified", detail="缺正式构建产物、Cargo .d 或工作目录")
            return result
        artifact, dep_info, cwd = ((folder / name).resolve() for name in names)
        result["formal"].update(artifact=str(artifact), dep_info=str(dep_info))
        if not present(artifact) or not present(dep_info):
            result["formal"].update(state="unverified", detail="缺正式产物或对应的 Cargo .d")
            return result
        with artifact.open("rb") as stream:
            checksum = hashlib.file_digest(stream, "sha256").hexdigest()
        result["formal"].update(invocation(folder, formal, checksum))
        inputs = dependencies(dep_info, artifact, cwd)
        if inputs is None:
            result["formal"].update(state="wrong_target", detail="Cargo .d 未声明指定的正式产物")
        elif not outputs or missing:
            result["formal"].update(state="unverified", detail="生成物缺失，无法核对正式依赖")
        elif any(p not in inputs for p in outputs):
            result["formal"].update(state="not_consumed", detail="正式产物的依赖列表未能覆盖声明的生成物",
                                    missing=[str(p) for p in outputs if p not in inputs or not present(p)])
        elif any(p.stat().st_mtime_ns > artifact.stat().st_mtime_ns for p in outputs):
            result["formal"].update(state="stale", detail="生成物晚于正式产物，需回读使用新输入的构建")
        elif result["formal"]["state"] == "recorded":
            result["formal"].update(state="consumed", detail="指定正式产物的依赖记录引用现有生成物")
    except (OSError, UnicodeError, ValueError) as error:
        result["team"].update(state="invalid", detail=str(error))
        result["generate"].update(state="invalid", detail=str(error))
        result["formal"].update(state="invalid", detail=str(error))
    return result
