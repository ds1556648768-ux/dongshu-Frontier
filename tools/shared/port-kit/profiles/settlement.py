from common import *
import shutil

def attach(c,out,src,replace):
    check(c['owner']=='single_primary','this adapter requires exactly one main actor per hunt')
    runtime=GU/'frontier-hunter-runtime'
    sys.path.insert(0,str(runtime))
    from state_rules import compile_rules
    path=GU/c['profile']
    rules=compile_rules(path)
    check('crate::fhr::Rule{' in rules,'no resolved state rule')
    (src/'state_rows.rs').write_text(rules,encoding='utf8')
    shutil.copy2(runtime/'api.rs',src/'fhr.rs')
    shutil.copy2(ROOT/'settlement.rs',src/'settlement.rs')
    lib=src/'lib.rs'
    s=replace(lib.read_text(), 'mod frame;', 'mod frame;\nmod fhr;\nmod state_rows;\nmod settlement;')
    s=replace(s,'BehaviorHooks{on_action_request:', 'BehaviorHooks{on_spawn:Some(settlement::spawn),on_action_request:')
    s=replace(s,'MonsterEntity{hooks:Some(&H),','MonsterEntity{on_hunter_hit:Some(settlement::hit),hooks:Some(&H),')
    s=replace(s,'unsafe{private_tick(ctx,a)}','settlement::update(ctx);\n unsafe{private_tick(ctx,a)}')
    s=replace(s,'extern "C" fn destroyed(actor:u32) {','extern "C" fn destroyed(actor:u32) {\n settlement::destroy(actor);')
    lib.write_text(s)
    save(out/'binding.json',dict(profile=c['profile'],routes=read(path.parent/read(path)['mapping']),native_callback='MonsterEntity.on_hunter_hit',protection_provider=False))
