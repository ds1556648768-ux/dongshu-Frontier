"""Static reader for the shell/marker/branch layout used by the UNKNOWN plugin.

Reports possible calls, never runtime execution. Unsupported guards stop extraction.
There is no clip → FX lookup table here.
"""
import operator
import re
import struct
from collections import defaultdict


def clean(path):
    return re.sub(r"//[^\n]*|/\*.*?\*/", "", path.read_text("utf8"), flags=re.S)


def block(text, token):
    start = text.index("{", text.index(token)+len(token))
    level = 0
    for i in range(start, len(text)):
        level += (text[i] == "{") - (text[i] == "}")
        if level == 0:
            return text[start+1:i]
    raise ValueError("unclosed Rust block: "+token)


def one(pattern, text):
    match = re.search(pattern, text, re.S)
    if not match:
        raise ValueError("unrecognized source expression "+pattern)
    return match[1]


def fx(text):
    return set(re.findall(r"\bFX_(\d+_\d+)\b", text))


def guard(expr, env):
    expr = expr.strip()
    if not expr:
        return True
    if expr.startswith("(") and expr.endswith(")"):
        return guard(expr[1:-1], env)
    for sep, op in (("||", any), ("&&", all)):
        parts, depth, start = [], 0, 0
        for i, ch in enumerate(expr):
            depth += (ch == "(") - (ch == ")")
            if depth == 0 and expr.startswith(sep,i):
                parts.append(expr[start:i])
                start = i+2
        if parts:
            return op([guard(p, env) for p in parts+[expr[start:]]])
    match = re.fullmatch(r"(\w+)\s*(==|!=|>=|<=|>|<)\s*(\d+)",expr)
    if not match:
        raise ValueError("unsupported GU condition: "+expr)
    name, test, n = match.groups()
    return {"==":operator.eq,"!=":operator.ne,">=":operator.ge,"<=":operator.le,
            ">":operator.gt,"<":operator.lt}[test](env[name],int(n))


def arms(text):
    # Numeric match arms in generated shell tables and plugin event dispatch.
    lines = re.split(r"(?m)^ +(?=(?:\d+|_)\b[^\n]*=>)", text)[1:]
    if not lines or sum(x.count("=>") for x in lines) != text.count("=>"):
        raise ValueError("unsupported shell dispatch")
    for line in lines:
        head, body = line.split("=>",1)
        ids, _, cond = head.strip().partition(" if ")
        if ids != "_":
            yield set(map(int,ids.split("|"))), cond, body.strip().rstrip(",")


class Reader:
    def __init__(self, base, cfg, lmt):
        src = base/cfg["src"]
        release = (base/cfg["bindings"]).parent
        self.lmt = lmt
        self.routes = clean(release/"routes.rs")
        self.shot = shot = clean(src/"projectile.rs")
        self.pcb = pcb = clean(release/"projectile_callbacks.rs")
        self.lib = clean(src/"lib.rs")
        self.srcfx = clean(src/"source_fx.rs")
        self.branches = clean(src/"branches.rs")
        self.patterns = {}
        for name in ("action_steps","action_shell52"):
            self.patterns[name] = re.findall(
                r"^ +\((\d+), (\d+), ([^)]+)\)(?: if bearing >= (\d+))? => (.*),$",
                block(self.routes,"fn "+name+"("),re.M)
        self.phase_steps = dict(re.findall(r"^\s+(\d+) => (&\[MotionStep.*),$",
                                           block(self.routes,"fn transition_steps("),re.M))
        self.dispatch = list(arms(block(shot,"match clip")))
        self.shells = list(arms(block(pcb,"fn shells(")))
        self.sky = list(arms(block(pcb,"fn sky_shells(")))
        self.paths = list(arms(block(block(shot,"fn launch("),"match clip")))
        self.constants = dict(re.findall(r"const (\w+): &\[Shell\] = &\[(.*?)\];",shot,re.S))
        self.beams = re.findall(r"FX_(\d+_\d+)",one(r"let route = (.*?);",block(shot,"fn draw_beam(")))
        self.flight = one(r"fireball:.*?shell.effect == port::FX_(\d+_\d+)",shot)
        self.land = re.search(r"shot.landing_burst\s*=\s*shot.fireball\s*&&\s*([^;]+);",shot)
        self.flame = "ground_fire::ignite(" in shot and "Effect::new(port::GROUND_FIRE" in clean(src/"ground_fire.rs")
        self.markers = defaultdict(list)
        self.index_markers()
        binding = clean(base/cfg["bindings"])
        self.rocks = []
        for name in re.findall(r"port::(ROCK_\w+_EFFECTS)\[",self.branches):
            self.rocks.extend(map(int,one(r"const "+name+r":[^=]+=\[([^]]+)\]",binding).split(",")))
        self.rocks = sorted(set(self.rocks))
        self.named = {"rock"+str(i): v for i,v in enumerate(self.rocks)}
        self.named["fire"] = int(one(r"const GROUND_FIRE\s*:\s*usize\s*=\s*(\d+)",binding))
        self.available = fx(shot+pcb+self.srcfx+self.branches)
        if block(self.routes,"fn particles(").strip() != "&[]":
            raise ValueError("routes::particles contains new procedural rows; extend reader")
        self.slot_check = block(self.routes,"fn is_slot_77(")
        self.previous = one(r"if clip != (\d+)",block(self.srcfx,"fn marker("))
        self.scene = int(one(r"if clip == Some\((\d+)\) && state.previous_clip",self.branches))
        self.scene_phase = int(one(r"if phase == (\d+) \{\s*if clip == Some",self.branches))
        self.wave = int(one(r"if clip == Some\((\d+)\)[^{]*\{\s*final_wave\(",self.branches))
        self.scene_fx = fx(block(self.branches,"impl Fall")) | fx(block(self.branches,"fn tick("))
        self.wave_fx = fx(block(self.branches,"fn final_wave("))
        self.clip_calls = defaultdict(set)
        self.inventory = []

    def index_markers(self):
        text = self.srcfx
        match = block(text,"match (clip, stamp)")
        pieces = re.split(r"(?m)^        (?=\(\d+,|_ =>)", match)[1:]
        for arm in pieces:
            head, body = arm.split("=>",1)
            routes = fx(body)
            for owner in re.findall(r"(\w+)::spawn\(",body):
                routes.update(fx(block(text,"impl "+owner+" ")))
            if "Some(Burst {" in body:
                routes.update(fx(block(text,"if let Some(burst)")))
            for c, stamps in re.findall(r"\((\d+), ([0-9 |]+)\)",head):
                for t in stamps.split("|"):
                    self.markers[int(c)].append((int(t),routes))
        if len(pieces) != match.count("=>"):
            raise ValueError("unparsed source marker arm")

    def pick(self,name,env):
        for g,k,p,t,v in self.patterns[name]:
            if (int(g),int(k)) != (env["group"],env["slot"]):
                continue
            if (p == "_" or str(env["phase"]) in p.split("|")) and env["bearing"] >= int(t or 0):
                return v
        raise ValueError(f"no {name} for {env}")

    def steps(self,identity):
        key,p,b = identity
        env = dict(phase=int(p),bearing=int(b),group=-1,slot=-1)
        if key.startswith("phase"):
            line = self.phase_steps[p]
        else:
            env["group"],env["slot"] = map(int,key.split(":"))
            line = self.pick("action_steps",env)
        steps = []
        for c,start,end in re.findall(r"MotionStep \{ clip: (\d+), start: (\d+), handoff: ([^,]+)",line):
            c = int(c)
            off = struct.unpack_from("<I",self.lmt,8+c*4)[0]
            if not off:
                raise ValueError(f"empty motion {c}")
            stop = struct.unpack_from("<I",self.lmt,off+8)[0]-1 if end=="u32::MAX" else int(end)
            steps.append((c,int(start),stop))
        if len(steps)!=line.count("MotionStep"):
            raise ValueError("unparsed steps "+line)
        return env,steps

    def select(self,table,env):
        for ids,cond,body in table:
            if env["clip"] not in ids:
                continue
            if cond == "source.is_some_and(|source| routes::action_shell52(phase, group, slot, source.bearing))":
                if self.pick("action_shell52",env)=="true":
                    return body
            elif guard(cond,env):
                return body
        return ""

    def shells_at(self,env,start,end):
        shot = self.shot
        if "projectile::update(" not in self.lib or "shot.update(" not in shot:
            return set()
        sky = self.select(self.sky,env)
        if sky:
            result = set()
            for name,frame in re.findall(r"(sky_\d+)\((\d+),",sky):
                if start <= int(frame) <= end:
                    result.update(fx(block(self.pcb,"fn "+name+"(")))
            return result
        if "Projectile::launch(" not in shot:
            return set()
        choice = self.select(self.dispatch,env)
        if choice:
            if choice.startswith("{"):
                branch = re.fullmatch(r"\{\s*if (.*?) \{ (\w+) \} else \{ (\w+) \}\s*\}",choice)
                if not branch:
                    raise ValueError("unsupported shell selection: "+choice)
                test, yes, no = branch.groups()
                choice = yes if guard(test,env) else no
            body = self.constants[choice]
            origin = shot
        else:
            body = self.select(self.shells,env)
            origin = self.pcb
        effects = set()
        for frame,route in re.findall(r"\bShell \{\s*frame: (\d+),[^}]*?effect: [\w:]*FX_(\d+_\d+)",body):
            if start <= int(frame) <= end:
                effects.add(route)
        if any(start <= int(t) <= end for t in re.findall(r"shell_eight\((\d+),",body)):
            effects.update(fx(block(origin,"fn shell_eight(")))
        if not effects:
            return effects
        path = self.select(self.paths,env)
        if "Path::Sweep" in path:
            effects.add(self.beams[0])
            effects.update(fx(block(shot,"if matches!(self.path, Path::Sweep { .. }) && !self.ground_fx_played")))
        if "Path::Mouth" in path:
            effects.add(self.beams[1])
        if self.flight in effects:
            if self.flame:
                effects.add("fire")
            if self.land and guard(self.land[1],env) and "if self.landing_burst" in shot:
                effects.update(fx(block(shot,"if self.landing_burst")))
        return effects

    def at(self,env,c,start,end):
        env = dict(env,clip=c)
        out = self.shells_at(env,start,end)
        if "source_fx::marker(" in self.lib:
            for stamp,keys in self.markers.get(c,()):
                if start <= stamp <= end:
                    out.update(keys)
            if c == int(self.previous) and guard(self.slot_check,env):
                out.update(fx(block(self.srcfx,"fn marker(")))
        if "branches::tick(" in self.lib:
            if c==self.scene and env["phase"]==self.scene_phase:
                out.update(self.scene_fx)
                out.update(self.named.keys()-{"fire"})
            if c==self.wave:
                out.update(self.wave_fx)
        self.clip_calls[c].update(out)
        return out

    def collect(self,identity):
        env,steps = self.steps(identity)
        result = set()
        for c,start,end in steps:
            keys = self.at(env,c,start,end)
            if keys:
                self.inventory.append(dict(action=identity[0],phase=env["phase"],bearing=env["bearing"],
                                           clip=c,start=start,end=end,routes=sorted(keys)))
                result.update(keys)
        return steps,result
