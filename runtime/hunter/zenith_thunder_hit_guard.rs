//! Suppress native contact on the local hunter during cardiac paralysis.
use super::*;

const CALL_ARGUMENTS: u32 = 0x16b3e4;
const CALL_HUMAN_CONTACT: u32 = 0x16b3ec;
const NEXT_HUMAN: u32 = 0x16b3f0;
static READY: AtomicBool = AtomicBool::new(false);

pub(super) fn ready() -> bool {
    READY.load(Ordering::Acquire)
}

extern "C" fn resume_at(hunter: u32) -> u32 {
    let address = if ready() && mhgu_sdk::service::on_game_thread()
        && super::zenith_thunder_runtime::protected(hunter)
    {
        NEXT_HUMAN
    } else {
        CALL_HUMAN_CONTACT
    };
    forge::mem::text_addr() + address
}

// The shared SDK hooks 16BB38 itself. This seam is in the native human
// roster loop immediately before that call, before any hit is recorded.
#[unsafe(naked)]
unsafe extern "C" fn contact_gate() {
    core::arch::naked_asm!(
        "push {{r0-r3,r12,lr}}",
        "vpush {{d0-d7}}",
        "vpush {{d16-d31}}",
        "vmrs r2,fpscr",
        "mrs r3,apsr",
        "push {{r2,r3}}",
        "mov r0,r7",
        "bl {resume}",
        "mov r12,r0",
        "pop {{r2,r3}}",
        "vmsr fpscr,r2",
        "msr APSR_nzcvq,r3",
        "vpop {{d16-d31}}",
        "vpop {{d0-d7}}",
        "ldr r0,[sp]",
        "mov r1,r5",
        "mov r2,r7",
        "ldr r3,[sp,#12]",
        "ldr lr,[sp,#20]",
        "str r12,[sp,#20]",
        "add sp,sp,#16",
        "pop {{r12,pc}}",
        resume = sym resume_at,
    )
}

pub(super) fn install() {
    if !mhgu_sdk::service::on_game_thread() || ready() {
        return;
    }
    let base = forge::mem::text_addr();
    let site = base + CALL_ARGUMENTS;
    if unsafe { read::<[u32; 4]>(base, CALL_ARGUMENTS) }
        != [0xe1a01005, 0xe1a02007, 0xeb0001d1, 0xe2866001]
    {
        return;
    }
    let mut original = core::ptr::null();
    let link = unsafe {
        forge::sys::hook::forge_hook_create(site as _, contact_gate as _, &mut original)
    };
    READY.store(
        !link.target.is_null() && !link.original.is_null() && !link.detour.is_null(),
        Ordering::Release,
    );
}
