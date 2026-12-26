"""Build the T142 A baseline or its first B candidate with the same table builder."""
import argparse
from pathlib import Path
import sys
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent))
import build_tables as base
TEXT=[
    "会心率提高30%。超出100%的部分按\r\n溢出量平方根的3倍取整，加到攻击。",
    "以无敌时间成功回避后攻击提高40。\r\n片手、双剑、穿龙棍14秒；重弩24秒；其余19秒。",
    "成功回避后按武器回复斩味。\r\n太刀5、片手8、双剑12、铳枪10、大锤4、穿龙棍3；其余近战6。",
    "成功防御后攻击力+8，最多+40。\r\n重弩自动盾不计；被击飞清空。",
    "攻击命中有20%几率回复所造成伤害的10%，\r\n单次1～10；每次攻击+3，最多+30，受伤清空。",
    "蓄满后60秒内物理肉质+5，强化移动、回避，\r\n加快收刀，保留原生防护；被击飞解除。",
    "攻击+50，会心+60，正会心倍率1.5。\r\n物理肉质+3，属性按武器+8／5／3；附匠、火场怪力，毅力无效。",
]
DOMINANCE = ("斗霸", 10, 341, "拔刀时攻击力提高至1.2倍，并持续消耗耐力。\r\n耐力耗尽后仍有效，收刀解除。")

HUNGER = ("断食", 10, 342, "耐力上限≤25且无强走时，会心率+50%，回避性能+1。")
HUNGER_2 = (20, 343, "饿狼+1", "饿狼+2",
            "耐力上限≤25且无强走时，会心率+50%，回避性能+2。\r\n正会心伤害倍率额外+0.10。")

STATUS_PURSUIT = ("异常追击", 10, 344,
                  "普通近战刀身命中对应异常的目标时，物理伤害×1.12。\r\n毒、麻在持续期间生效；睡眠仅限原生唤醒首击。")

STATUS_PROJECTILES = ("异常追击", 10, 344,
                     "普通近战、弩弹和弓瓶命中对应异常的目标时，物理伤害×1.12。\r\n毒、麻在持续期间生效；睡眠仅限原生唤醒首击。")

STATUS_WORLD = ("异常追击", 10, 344,
               "普通近战、弩弹、弓瓶及携带武器异常的已接派生命中时，\r\n对应毒、麻活动期间物理伤害×1.12。睡眠仅限原生唤醒首击。")

ASSAULT = ("幕无", 10, 345,
           "直接攻击连续命中达到武器阈值时，会心率+20%／30%。\r\n正会心倍率+0.05／0.10。10秒无有效命中清空。")

BREAKTHROUGH = ("一点突破", 10, 346,
                "对同一部位的直接攻击累计150动作值后，该部位物理肉质+5。\r\n该部位8秒无有效命中时清空。")

ONSLAUGHT = ("猛进", 10, 347,
             "拔刀时，直接命中累计30／300动作点，攻击力+20／50。\r\n成功防御加30点，收刀归零。")

REFLECTION = ("反射", 10, 348,
               "成功防御直接怪物来袭时，对来袭怪物反击。\r\n无会心，动作值20。")
REFLECTION_TIERS = (
    (15,349,"反射+1","反射+2",REFLECTION[-1].replace("20。","30。")),
    (20,350,"反射+1","反射+3",REFLECTION[-1].replace("20。","40。")),
)

ICE_FIELD = ("冰界创生", 10, 351,
              "直接命中5／10／20次展开三档冰界，每秒按基础攻击3%／6%／9%造成伤害。\r\n按怪物承伤结算。停手每8秒降一档，睡眠目标不受影响。")

OPENING = ("空隙", 10, 329,
           "通常弹、贯通弹和常规箭在原生有效距离中段命中时，距离倍率+0.10。\r\n贯通每段独立判定。")

OPENING_EXTENDED = ("空隙", 10, 329,
                    "通常弹、贯通弹、彻甲弹着、重击弹和有有效距离的箭，\r\n命中原有效距离中段时，距离倍率+0.10。贯通逐段判定。")

ONSLAUGHT_RUNNING = ("猛进", 10, 347,
                     "拔刀时，直接命中累计30／300动作点，攻击力+20／50。\r\n防御加30点，收刀归零。满档免除已接拔刀疾跑耗耐。")

REFLECTION_PROJECTILE = ("反射", 10, 348,
                         "成功防御怪物直接攻击或可追溯根怪的原生投射物时，\r\n对来袭怪物反击，无会心，动作值20。")
REFLECTION_PROJECTILE_TIERS = tuple(
    (threshold, effect, name, tier, REFLECTION_PROJECTILE[-1].replace("20。", f"{motion}。"))
    for (threshold,effect,name,tier,_),motion in zip(REFLECTION_TIERS,(30,40))
)

CONSUMPTION = ("消费特效", 10, 330,
               "普通斩击可额外消耗1点斩味，令该击攻击+45。\r\n弓射击可额外消耗1瓶，强击瓶倍率+0.15。")

PROVOCATION = ("煽动", 10, 331,
               "连续3次直接命中后增加对目标的仇恨。\r\n保持其正常仇恨时，该怪造成伤害×0.90；脱离冷却30秒。")

CHEER = ("喝", 10, 332,
         "+10 赤魂增加自身攻击10，击中队友使其攻击+15。\r\n-10 青魂增加自身防御30，击中队友防御+60并解除毒。两色可共存120秒。")

LION_TREE = ("狮子奋迅", "10点启用。直接命中和成功回避／原生精防双门槛升阶。\r\n攻击+20／40／60、会心+5／10／20，属性和异常×1.05／1.10／1.15；受伤倒地清空。")

def include_lion_tree(entry):
    import struct
    extend=base.extend
    messages=base.messages
    def with_tree(name,width,count,rows):
        if name=="skillTypeData.skt":
            rows.append(struct.pack('<IB7H',229,0,0,0,0,0,0,0,0))
        return extend(name,width,count,rows)
    def with_text(lang,name,first,entries,source=None):
        if name=="skillTypeData":
            entries=[*entries,entry]
        return messages(lang,name,first,entries,source)
    base.extend=with_tree
    base.messages=with_text

class Quiet:
    def update(self,*args,**kwargs):
        pass
if __name__=="__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--dominance", action="store_true")
    parser.add_argument("--hunger", action="store_true")
    parser.add_argument("--status-pursuit", action="store_true")
    parser.add_argument("--status-projectiles", action="store_true")
    parser.add_argument("--status-world", action="store_true")
    parser.add_argument("--assault", action="store_true")
    parser.add_argument("--breakthrough", action="store_true")
    parser.add_argument("--onslaught", action="store_true")
    parser.add_argument("--reflection", action="store_true")
    parser.add_argument("--ice-field", action="store_true")
    parser.add_argument("--opening", action="store_true")
    parser.add_argument("--opening-extended", action="store_true")
    parser.add_argument("--consumption", action="store_true")
    parser.add_argument("--movement-reflection", action="store_true")
    parser.add_argument("--provocation", action="store_true")
    parser.add_argument("--cheer", action="store_true")
    parser.add_argument("--lion", action="store_true")
    parser.add_argument("--flow-dive", action="store_true")
    parser.add_argument("--assault-axe", action="store_true")
    parser.add_argument("--cheer-paralysis", action="store_true")
    parser.add_argument("--guard-followup", action="store_true")
    parser.add_argument("--installed-styles", action="store_true")
    parser.add_argument("--custom-weapon-guards", action="store_true")
    parser.add_argument("--followup-sources", action="store_true")
    parser.add_argument("--review-fixes", action="store_true")
    args = parser.parse_args()
    args.followup_sources |= args.review_fixes
    args.custom_weapon_guards |= args.followup_sources
    args.installed_styles |= args.custom_weapon_guards
    args.guard_followup |= args.installed_styles
    args.cheer_paralysis |= args.guard_followup
    args.assault_axe |= args.cheer_paralysis
    args.flow_dive |= args.assault_axe
    args.lion |= args.flow_dive
    args.cheer |= args.lion
    args.provocation |= args.cheer
    args.movement_reflection |= args.provocation
    args.consumption |= args.movement_reflection
    args.opening_extended |= args.consumption
    args.opening |= args.opening_extended
    args.ice_field |= args.opening
    args.reflection |= args.ice_field
    args.onslaught |= args.reflection
    args.breakthrough |= args.onslaught
    args.assault |= args.breakthrough
    args.status_world |= args.assault
    args.status_projectiles |= args.status_world
    args.status_pursuit |= args.status_projectiles
    args.hunger |= args.status_pursuit
    assert len(base.SKILLS)==len(TEXT)==7
    candidate = "b-hunger" if args.hunger else "b-dominance" if args.dominance else "a-data"
    if args.status_pursuit:
        candidate = "b-status-pursuit"
    if args.status_projectiles:
        candidate = "b-status-projectiles"
    if args.status_world:
        candidate = "b-status-world"
    if args.assault:
        candidate = "b-assault"
    if args.breakthrough:
        candidate = "b-breakthrough"
    if args.onslaught:
        candidate = "b-onslaught"
    if args.reflection:
        candidate = "b-reflection"
    if args.ice_field:
        candidate = "b-ice-field"
    if args.opening:
        candidate = "b-opening"
    if args.opening_extended:
        candidate = "b-opening-extended"
    if args.consumption:
        candidate = "b-consumption"
    if args.movement_reflection:
        candidate = "b-movement-reflection"
    if args.provocation:
        candidate = "b-provocation"
    if args.cheer:
        candidate = "b-cheer"
    if args.lion:
        candidate = "b-lion"
        lion_entry=LION_TREE
        if args.guard_followup:
            lion_entry=(LION_TREE[0],LION_TREE[1].replace("成功回避／原生精防", "成功回避／已支持的精防与防御反击"))
        include_lion_tree(lion_entry)
    if args.flow_dive:
        candidate = "b-flow-dive"
    if args.assault_axe:
        candidate = "b-assault-axe"
    if args.cheer_paralysis:
        candidate = "b-cheer-paralysis"
    if args.guard_followup:
        candidate = "b-guard-followup"
    if args.installed_styles:
        candidate = "b-installed-styles"
    if args.custom_weapon_guards:
        candidate = "b-custom-weapon-guards"
    if args.followup_sources:
        candidate = "b-followup-sources"
    if args.review_fixes:
        candidate = "b-public-api-v1-review-fixes"
    base.OUT=HERE/"dist"/candidate/"romfs/nativeNX"
    base.SKILLS=[(name,need,skill,new) for (name,need,skill,_),new in zip(base.SKILLS,TEXT)]
    if args.lion:
        base.SKILLS[3]=(*base.SKILLS[3][:3],
            "成功防御后攻击力+8，原生精防计两层，最多+40。\r\n重弩自动盾不计；被击飞清空。")
    if args.guard_followup:
        base.SKILLS[3]=(*base.SKILLS[3][:3],base.SKILLS[3][3].replace("原生精防计两层", "原生精防与极型大剑精准防御计两层"))
    if args.custom_weapon_guards:
        base.SKILLS[3]=(*base.SKILLS[3][:3],base.SKILLS[3][3].replace("原生精防与极型大剑精准防御", "原生精防、极型大剑和磁斩锤精准防御"))
    if args.flow_dive:
        base.SKILLS[2]=(*base.SKILLS[2][:3], TEXT[2].replace("其余近战6。", "其余近战6。紧急回避成功回复2。"))
    if args.dominance or args.hunger:
        base.SKILLS.append(DOMINANCE)
    if args.hunger:
        base.SKILLS[4] = (*base.SKILLS[4][:3], TEXT[4].replace("单次1～10；每次攻击+3", "单次1～10；每次触发攻击力+3"))
        base.SKILLS.append(HUNGER)
    if args.status_pursuit:
        base.SKILLS.append(STATUS_WORLD if args.status_world else
                           STATUS_PROJECTILES if args.status_projectiles else STATUS_PURSUIT)
    if args.assault:
        base.SKILLS.append(ASSAULT)
    if args.breakthrough:
        base.SKILLS.append(BREAKTHROUGH)
    if args.onslaught:
        base.SKILLS.append(ONSLAUGHT_RUNNING if args.movement_reflection else ONSLAUGHT)
    tiers={218:(HUNGER_2,)} if args.hunger else {}
    if args.reflection:
        base.SKILLS.append(REFLECTION_PROJECTILE if args.movement_reflection else REFLECTION)
        tiers[223]=REFLECTION_PROJECTILE_TIERS if args.movement_reflection else REFLECTION_TIERS
    if args.ice_field:
        base.SKILLS.append(ICE_FIELD)
    if args.opening:
        base.SKILLS.append(OPENING_EXTENDED if args.opening_extended else OPENING)
    if args.consumption:
        base.SKILLS.append(CONSUMPTION)
    if args.provocation:
        base.SKILLS.append(PROVOCATION)
    if args.cheer:
        base.SKILLS.append((*CHEER[:3], CHEER[3].replace("解除毒", "解除中毒、麻痹和原生防御下降" if args.followup_sources else "解除中毒和麻痹"))
                           if args.cheer_paralysis else CHEER)
    base.build(Quiet(), jewel_count=len(TEXT), extra_tiers=tiers)
    if args.cheer:
        import struct
        table=base.OUT/"table/skillTypeData.skt"
        data=bytearray(table.read_bytes())
        struct.pack_into('<3H',data,8+19*228+5,332,332,332)
        table.write_bytes(data)
        base.pack_resident()
