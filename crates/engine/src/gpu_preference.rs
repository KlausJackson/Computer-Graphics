//! Laptops with two GPUs run OpenGL programs on the slow one by default. Their Windows
//! drivers look for these symbols in the executable; each game's `build.rs` exports them.

#[allow(non_upper_case_globals)]
#[no_mangle]
pub static NvOptimusEnablement: u32 = 1;

#[allow(non_upper_case_globals)]
#[no_mangle]
pub static AmdPowerXpressRequestHighPerformance: u32 = 1;
