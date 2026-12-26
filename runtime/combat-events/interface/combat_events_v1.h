#ifndef GU_COMBAT_EVENTS_V1_H
#define GU_COMBAT_EVENTS_V1_H
#include <stdint.h>
#define GU_CBE_NAME "dongshu::CombatEventsV1"
#define GU_CBE_MAGIC UINT32_C(0x31454243)
#define GU_CBE_NATIVE_SERIAL UINT32_C(0x80000000)
enum GuCbeKind { GU_CBE_DAMAGE=1, GU_CBE_DEFENSE, GU_CBE_HURT, GU_CBE_DRAW,
    GU_CBE_SHEATHE, GU_CBE_PRECISE, GU_CBE_COUNTER, GU_CBE_EVADE };
enum GuCbeEvidence { GU_CBE_AUTOMATIC=1, GU_CBE_REPORTED, GU_CBE_SDK_TAGGED, GU_CBE_EXCLUSIVE_ACTION, GU_CBE_EXPANDED_CONTACT };
enum GuCbeCapabilities { GU_CBE_CAP_DAMAGE=1, GU_CBE_CAP_FHR=2, GU_CBE_CAP_DRAW=4, GU_CBE_CAP_COLLISION=8, GU_CBE_CAP_GUARD=16 };
typedef struct {
    uint32_t seq, scope, kind, evidence, source, source_kind, serial, amount;
    uint32_t species, part, hunter_slot, weapon, style, area;
} GuCbeEvent;
typedef struct { uint32_t scope, kind, source, source_kind, serial; } GuCbeReport;
typedef struct { uint32_t scope, newest, oldest, capabilities; } GuCbeSnapshot;
typedef struct {
    uint32_t size, version;
    int32_t (*snapshot)(GuCbeSnapshot*);
    int32_t (*next)(uint32_t scope,uint32_t after,GuCbeEvent*);
    int32_t (*report)(const GuCbeReport*);
} GuCbeApi;
#endif
