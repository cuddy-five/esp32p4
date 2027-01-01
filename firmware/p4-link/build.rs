//! Keep the P4 linker script and map local to this binary and target.

use std::{env, error::Error, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rustc-check-cfg=cfg(p4_link)");
    if env::var("TARGET")? == "riscv32imafc-unknown-none-elf" {
        let out = env::var("OUT_DIR")?;
        if !Path::new(&out).is_absolute() || out.contains(['\r', '\n']) {
            return Err("expected an absolute, single-line Cargo output path".into());
        }
        println!("cargo::rustc-cfg=p4_link");
        println!("cargo::rustc-link-arg-bin=p4-link=-Tlinkall.x");
        println!("cargo::rustc-link-arg-bin=p4-link=-Map={out}/p4-link.map");
    }
    Ok(())
}
