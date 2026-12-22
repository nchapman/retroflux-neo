//! Offline, read-only reset probe. Never logs paths or ROM contents.

use native_retroflux_neo::mvs::ProgramBus;
use std::ffi::OsStr;
use std::io::Read;

fn archive(path: &OsStr) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(32 * 1024 * 1024 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("cannot read archive: {}", e.kind()))?;
    Ok(bytes)
}

fn work_ram_stack(stack: u32) -> bool {
    // m68ki_push_32 predecrements SP: one past RAM is a valid empty stack.
    stack & 1 == 0 && (0x100004..=0x200000).contains(&stack)
}

#[test]
fn first_long_push_must_fit_in_work_ram() {
    assert!(work_ram_stack(0x200000));
    assert!(work_ram_stack(0x100004));
    assert!(!work_ram_stack(0x100002));
    assert!(!work_ram_stack(0x100005));
    assert!(!work_ram_stack(0x200002));
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [game, firmware] = args.as_slice() else {
        return Err("usage: mvs_reset PARENT.zip neogeo.zip".into());
    };
    let mut bus = ProgramBus::load(&archive(game)?, &archive(firmware)?)?;
    let reset = bus.reset_fetch()?;
    if !work_ram_stack(reset.stack) || !(0xc00080..0xc20000).contains(&reset.pc) {
        return Err("expected an MVS work RAM stack and BIOS entry point".into());
    }
    println!(
        "{}: MVS_EUR vectors and first BIOS word fetched; no CPU execution",
        reset.set
    );
    Ok(())
}
