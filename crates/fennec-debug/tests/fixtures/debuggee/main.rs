//! The program the debug host tests debug: known functions, locals and
//! lines. The tests find lines by their `MARK:` comments, so this file can
//! be edited freely as long as the marks stay on the right statements.
//!
//! `fennec-debuggee [run|loop|crash|break|inspect]`: `run` computes and exits with
//! the code in `FENNEC_DEBUGGEE_EXIT`, `loop` computes then spins until
//! killed, `crash` writes to an invalid address (an access violation
//! nothing handles), `break` writes to the debugger output, runs a
//! breakpoint instruction (what Unreal's `ensure` does under a debugger)
//! and exits like `run`, `inspect` calls [`inspect`] then exits like `run`.

use std::hint::black_box;

#[derive(Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[inline(never)]
fn add(a: i32, b: i32) -> i32 {
    let sum = a + b; // MARK: add_sum
    black_box(sum)
}

#[inline(never)]
fn compute(p: Point) -> i32 {
    let count = 40; // MARK: compute_count
    let total = add(p.x, count); // MARK: compute_call
    black_box(total + p.y) // MARK: compute_after
}

/// Values the locals tests look at: a string and a vector (shown by Rust's
/// own natvis, embedded in the PDB), a long string, a struct with a test
/// natvis (`tests/fixtures/point.natvis`), a pointer to it and one to
/// memory that cannot be read.
#[inline(never)]
fn inspect(p: Point) -> usize {
    let name = String::from("fennec");
    let long = "x".repeat(1500);
    let items: Vec<u32> = (0..250).collect();
    let origin = &p as *const Point;
    let dangling = black_box(0x10usize) as *const Point;
    black_box((&name, &long, &items, origin, dangling)); // MARK: inspect_values
    name.len() + long.len() + items.len()
}

#[inline(never)]
fn tick(n: u64) -> u64 {
    black_box(n.wrapping_add(1)) // MARK: tick_body
}

#[inline(never)]
fn spin() -> ! {
    let mut n = 0u64;
    loop {
        n = tick(n);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[inline(never)]
fn crash() {
    // Not null (the standard library checks that), but never mapped.
    let address = black_box(0x10usize) as *mut i32;
    unsafe { std::ptr::write_volatile(address, 1) } // MARK: crash_write
}

/// `OutputDebugString` then `__debugbreak`.
#[inline(never)]
fn debug_break() {
    #[cfg(windows)]
    unsafe {
        windows::Win32::System::Diagnostics::Debug::OutputDebugStringW(windows::core::w!(
            "hello from the debuggee\n"
        ));
    }
    #[cfg(target_arch = "x86_64")]
    unsafe {
        std::arch::asm!("int3"); // MARK: debug_break
    }
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let p = Point { x: 2, y: 3 };
    let result = compute(p); // MARK: main_call
    match mode.as_str() {
        "loop" => spin(),
        "inspect" => {
            black_box(inspect(p));
            exit(result)
        }
        "crash" => crash(),
        "break" => {
            debug_break();
            exit(result)
        }
        _ => exit(result),
    }
}

/// 2 + 40 + 3 = 45: exits with the code the test passes in the
/// environment of `launch`, 99 if the computation went wrong.
fn exit(result: i32) -> ! {
    let code: i32 = std::env::var("FENNEC_DEBUGGEE_EXIT")
        .ok()
        .and_then(|c| c.parse().ok())
        .unwrap_or(1);
    std::process::exit(if result == 45 { code } else { 99 })
}
