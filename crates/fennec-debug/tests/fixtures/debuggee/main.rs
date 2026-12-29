//! The program the debug host tests debug: known functions, locals and
//! lines. The tests find lines by their `MARK:` comments, so this file can
//! be edited freely as long as the marks stay on the right statements.
//!
//! `fennec-debuggee [run|loop|crash|break|asserts|inspect|slow]`: `run` computes and exits with
//! the code in `FENNEC_DEBUGGEE_EXIT`, `loop` computes then spins until
//! killed, `crash` writes to an invalid address (an access violation
//! nothing handles), `break` writes to the debugger output, runs a
//! breakpoint instruction (what Unreal's `ensure` does under a debugger)
//! and exits like `run`, `asserts` breaks as Unreal's assertions do
//! ([`unreal`]) and exits like `run`, `inspect` calls [`inspect`] then exits like `run`,
//! `slow` calls [`slow`] then exits like `run`.

use std::hint::black_box;

#[derive(Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

/// Slots of which some are free (`used`), as in Unreal's `TMap`; shown by a
/// test natvis, with the free ones left out and the others named.
#[derive(Clone, Copy)]
struct Slots {
    used: u32,
    values: [i32; 4],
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
/// memory that cannot be read, a container with named items.
#[inline(never)]
fn inspect(p: Point) -> usize {
    let name = String::from("fennec");
    let long = "x".repeat(1500);
    let items: Vec<u32> = (0..250).collect();
    let origin = &p as *const Point;
    let dangling = black_box(0x10usize) as *const Point;
    let slots = Slots {
        used: 0b1101,
        values: [10, 11, 12, 13],
    };
    black_box((slots.used, slots.values));
    black_box((&name, &long, &items, origin, dangling, &slots)); // MARK: inspect_values
    name.len() + long.len() + items.len()
}

/// A line that takes longer than the host's waits.
#[inline(never)]
fn slow() {
    std::thread::sleep(std::time::Duration::from_millis(1000)); // MARK: slow_line
    black_box(0); // MARK: slow_after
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

/// Breaks laid out as those of UE 5.7's assertion macros: a call to a
/// function named as Unreal's, then `int3` in the calling function.
#[cfg(target_arch = "x86_64")]
mod unreal {
    use std::hint::black_box;

    #[allow(non_snake_case)]
    pub mod UE {
        pub mod Assert {
            pub mod Private {
                #[inline(never)]
                pub extern "C" fn ExecCheckImplInternal() {
                    std::hint::black_box(1);
                }
                #[inline(never)]
                pub extern "C" fn EnsureFailed() {
                    std::hint::black_box(2);
                }
            }
        }
    }

    #[allow(non_snake_case)]
    pub mod FDebug {
        #[inline(never)]
        pub extern "C" fn CheckVerifyFailedImpl2() {
            std::hint::black_box(3);
        }
    }

    /// The `FString` argument destroyed before the break.
    #[allow(non_snake_case)]
    pub mod FMemory {
        #[inline(never)]
        pub extern "C" fn Free() {
            std::hint::black_box(4);
        }
    }

    #[inline(never)]
    extern "C" fn other_call() {
        black_box(5);
    }

    /// `ensure(ok); other_call(); __debugbreak();`: the ensure passed, the
    /// break is not its own.
    #[inline(never)]
    pub fn passed_ensure_then_break() {
        unsafe {
            std::arch::asm!(
                "sub rsp, 32",
                "jmp 2f",
                "call {}",
                "2:",
                "call {}",
                "nop",
                "int3",
                "add rsp, 32",
                sym UE::Assert::Private::ExecCheckImplInternal,
                sym other_call,
                clobber_abi("C"),
            );
        }
    }

    /// The same with a call through a register, which is not decoded.
    #[inline(never)]
    pub fn passed_ensure_then_virtual_call() {
        unsafe {
            std::arch::asm!(
                "sub rsp, 32",
                "lea rax, [rip + {}]",
                "jmp 2f",
                "call {}",
                "2:",
                "call rax",
                "nop",
                "int3",
                "add rsp, 32",
                sym other_call,
                sym UE::Assert::Private::ExecCheckImplInternal,
                clobber_abi("C"),
            );
        }
    }

    /// An imported function is called through a pointer.
    static IMPORTED: extern "C" fn() = UE::Assert::Private::ExecCheckImplInternal;

    #[inline(never)]
    pub fn ensure() {
        unsafe {
            std::arch::asm!(
                "sub rsp, 32",
                "call qword ptr [rip + {}]",
                "nop",
                "int3",
                "add rsp, 32",
                sym IMPORTED,
                clobber_abi("C"),
            );
        }
    }

    #[inline(never)]
    pub fn ensure_msgf() {
        unsafe {
            std::arch::asm!(
                "sub rsp, 32",
                "call {}",
                "call {}",
                "nop",
                "int3",
                "add rsp, 32",
                sym UE::Assert::Private::EnsureFailed,
                sym FMemory::Free,
                clobber_abi("C"),
            );
        }
    }

    /// As the optimizer lays it out: the break is the one of an ensure of
    /// the same function.
    #[inline(never)]
    pub fn check() {
        unsafe {
            std::arch::asm!(
                "sub rsp, 32",
                "call {}",
                "jmp 2f",
                "call {}",
                "2:",
                "nop",
                "int3",
                "add rsp, 32",
                sym FDebug::CheckVerifyFailedImpl2,
                sym UE::Assert::Private::ExecCheckImplInternal,
                clobber_abi("C"),
            );
        }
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
        "slow" => {
            slow();
            exit(result)
        }
        #[cfg(target_arch = "x86_64")]
        "asserts" => {
            unreal::ensure();
            unreal::ensure_msgf();
            unreal::check();
            unreal::passed_ensure_then_break();
            unreal::passed_ensure_then_virtual_call();
            exit(result)
        }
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
