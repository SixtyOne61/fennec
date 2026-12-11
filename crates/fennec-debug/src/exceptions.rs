//! Exception codes the host reports, and what it does with them.

/// `int3`, `__debugbreak`, `DebugBreak`: Unreal's `ensure` and `check` with
/// a debugger attached.
pub const BREAKPOINT: u32 = 0x8000_0003;
/// The same from x86 code running under WOW64.
pub const WX86_BREAKPOINT: u32 = 0x4000_001F;
pub const SINGLE_STEP: u32 = 0x8000_0004;
pub const WX86_SINGLE_STEP: u32 = 0x4000_001E;
pub const ACCESS_VIOLATION: u32 = 0xC000_0005;

/// A breakpoint instruction: always a stop.
pub fn is_breakpoint(code: u32) -> bool {
    code == BREAKPOINT || code == WX86_BREAKPOINT
}

/// Codes whose event filters the host leaves as DbgEng sets them (they are
/// how the debugger itself works); every other exception stops only at its
/// second chance.
pub fn keeps_engine_filter(code: u32) -> bool {
    is_breakpoint(code)
        || code == SINGLE_STEP
        || code == WX86_SINGLE_STEP
        // Ctrl+C and Ctrl+Break sent to a console debuggee.
        || code == 0x4001_0005
        || code == 0x4001_0008
}

/// A readable name for common codes.
pub fn name(code: u32) -> Option<&'static str> {
    Some(match code {
        BREAKPOINT | WX86_BREAKPOINT => "Debug break",
        ACCESS_VIOLATION => "Access violation",
        0xC000_00FD => "Stack overflow",
        0xC000_0094 => "Integer division by zero",
        0xC000_0095 => "Integer overflow",
        0xC000_008E => "Float division by zero",
        0xC000_001D => "Illegal instruction",
        0xC000_0096 => "Privileged instruction",
        0xC000_0006 => "In-page error",
        0xC000_0374 => "Heap corruption",
        0xC000_0409 => "Stack buffer overrun (fast fail)",
        0xC000_0420 => "Assertion failure",
        0xE06D_7363 => "C++ exception",
        0xE043_4352 => "CLR exception",
        _ => return None,
    })
}

/// `Access violation (0xC0000005)`, or `Exception 0x...` for an unknown code.
pub fn describe(code: u32) -> String {
    match name(code) {
        Some(name) => format!("{name} (0x{code:08X})"),
        None => format!("Exception 0x{code:08X}"),
    }
}

/// `Module!Name` or `Name` → `Name`, without a `+0x...` displacement.
fn function_of(frame: &str) -> &str {
    let name = frame.split_once('!').map_or(frame, |(_, n)| n);
    name.split_once("+0x").map_or(name, |(n, _)| n).trim()
}

/// The function that defines a lambda (`A::F::__l2::<lambda_1>::operator()`
/// → `A::F`), or `None` when `name` is not a lambda.
fn lambda_owner(name: &str) -> Option<String> {
    let (owner, _) = name.split_once("::<lambda_")?;
    let parts: Vec<&str> = owner
        .split("::")
        .filter(|p| !(p.starts_with("__l") && p[3..].chars().all(|c| c.is_ascii_digit())))
        .collect();
    Some(parts.join("::"))
}

/// Whether a debug break comes from an Unreal `ensure`, from the names of
/// the top frames of the stopped thread (`Module!Name+0x...`, top first).
///
/// `ensure` breaks inside a lambda of its own (`FORCENOINLINE`, cold code),
/// called by `DispatchCheckVerify` (UE 5) or by the function the `ensure`
/// is in. `check` and `checkf` break in the function itself, after their
/// lambda has returned. A `check` inside a lambda called by its own
/// function looks like an ensure: it then goes on, and fails as a crash.
pub fn is_ensure_break(frames: &[&str]) -> bool {
    let [top, caller, ..] = frames else {
        return false;
    };
    let (top, caller) = (function_of(top), function_of(caller));
    let Some(owner) = lambda_owner(top) else {
        return false;
    };
    caller.contains("DispatchCheckVerify") || (!owner.is_empty() && caller == owner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensures_are_told_from_checks_by_their_frames() {
        // UE 5: the ensure's lambda, called by `DispatchCheckVerify`.
        assert!(is_ensure_break(&[
            "UnrealEditor-Bastion!ABastionCharacter::Tick::__l7::<lambda_3>::operator()+0x5c",
            "UnrealEditor-Bastion!DispatchCheckVerify<bool,`ABastionCharacter::Tick'::`7'::<lambda_3> >+0x12",
            "UnrealEditor-Bastion!ABastionCharacter::Tick+0x1a0",
        ]));
        // Called by the function that holds it.
        assert!(is_ensure_break(&[
            "Game!AFoo::Bar::__l2::<lambda_1>::operator()+0x20",
            "Game!AFoo::Bar+0x40",
        ]));
        // `check` / `checkf`: the break is in the function itself.
        assert!(!is_ensure_break(&[
            "Game!AFoo::Bar+0x44",
            "Game!AFoo::Tick+0x10"
        ]));
        // A lambda called by something else (a delegate): not an ensure.
        assert!(!is_ensure_break(&[
            "Game!AFoo::Bar::__l2::<lambda_1>::operator()+0x20",
            "Game!TBaseFunctorDelegateInstance<...>::Execute+0x10",
        ]));
        assert!(!is_ensure_break(&["Game!AFoo::Bar+0x44"]));
        assert!(!is_ensure_break(&[]));
    }

    #[test]
    fn describes_known_and_unknown_codes() {
        assert_eq!(describe(ACCESS_VIOLATION), "Access violation (0xC0000005)");
        assert_eq!(describe(0xC00000FD), "Stack overflow (0xC00000FD)");
        assert_eq!(describe(0x1234), "Exception 0x00001234");
    }

    #[test]
    fn breakpoints_keep_their_filter_access_violations_do_not() {
        assert!(is_breakpoint(BREAKPOINT));
        assert!(keeps_engine_filter(BREAKPOINT));
        assert!(keeps_engine_filter(SINGLE_STEP));
        assert!(!keeps_engine_filter(ACCESS_VIOLATION));
        assert!(!is_breakpoint(ACCESS_VIOLATION));
    }
}
