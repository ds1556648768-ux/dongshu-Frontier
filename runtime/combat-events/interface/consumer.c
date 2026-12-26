#include "combat_events_v1.h"
#include <stddef.h>
_Static_assert(sizeof(GuCbeEvent)==56, "event");
_Static_assert(sizeof(GuCbeSnapshot)==16, "snapshot");
_Static_assert(sizeof(GuCbeReport)==20, "report");
_Static_assert(sizeof(GuCbeApi)==20, "ARM32 ABI table");
_Static_assert(offsetof(GuCbeApi,report)==16, "ARM32 call slot");

typedef void (*GuCbeConsume)(const GuCbeEvent*);
void drain(const GuCbeApi *api, GuCbeSnapshot *state, uint32_t *cursor, GuCbeConsume consume) {
    GuCbeSnapshot now;
    if (!api || api->version!=1 || api->size<sizeof *api || api->snapshot(&now)!=1) return;
    if (now.scope!=state->scope || (now.oldest && *cursor<now.oldest-1)) {
        *cursor=now.oldest ? now.oldest-1 : 0;
    }
    *state=now;
    if (!now.scope) return;
    GuCbeEvent event;
    while (*cursor<now.newest && api->next(now.scope,*cursor,&event)==1) {
        *cursor=event.seq;
        consume(&event);
    }
}
int report_counter(const GuCbeApi *api, uint32_t hit_serial) {
    GuCbeSnapshot now;
    if (!api || api->version!=1 || api->size<sizeof *api || api->snapshot(&now)!=1 || !now.scope) return -2;
    const GuCbeReport report={now.scope,GU_CBE_COUNTER,UINT32_C(0x57504158),1,hit_serial};
    return api->report(&report);
}

/* Explicit native correlation, only when this serial comes from the same GU receipt. */
int report_precise_native(const GuCbeApi *api, uint16_t native_serial) {
    GuCbeSnapshot now;
    if (!api || api->version!=1 || api->size<sizeof *api || api->snapshot(&now)!=1 || !now.scope) return -2;
    const GuCbeReport report={now.scope,GU_CBE_PRECISE,UINT32_C(0x57504158),1|GU_CBE_NATIVE_SERIAL,native_serial};
    return api->report(&report);
}
