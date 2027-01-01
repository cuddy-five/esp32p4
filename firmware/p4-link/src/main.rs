//! Link check only. No peripheral setup, boot descriptor or wallet operations.

#![cfg_attr(p4_link, no_std)]
#![cfg_attr(p4_link, no_main)]

#[cfg(all(target_os = "none", not(p4_link)))]
compile_error!("p4-link requires riscv32imafc-unknown-none-elf");

// Linked only for its memory layout script, linkall.x. No descriptor is emitted.
#[cfg(p4_link)]
use esp_bootloader_esp_idf as _;

#[cfg(p4_link)]
#[esp_hal::main]
fn main() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(p4_link)]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

/// Keep host workspace tests and Clippy independent of the device runtime.
#[cfg(not(target_os = "none"))]
fn main() {}
