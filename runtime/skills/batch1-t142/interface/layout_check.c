#include "frontier_skills_v1.h"
#include <stddef.h>
_Static_assert(sizeof(FskGrant)==12,"grant ABI");
_Static_assert(sizeof(FskSkillState)==80,"query ABI");
_Static_assert(offsetof(FskSkillState,multiplier_bps)==68,"query layout");
_Static_assert(sizeof(FskApiV1)==32,"ARM32 dispatch ABI");
_Static_assert(offsetof(FskApiV1,trigger)==28,"dispatch layout");
uint32_t query_lion(const FskApiV1 *api,FskSkillState *out) {
    if (!api || api->version!=1 || api->size<sizeof(*api)) return FSK_INVALID;
    return api->query(0,FSK_LION,0,UINT32_MAX,out);
}
