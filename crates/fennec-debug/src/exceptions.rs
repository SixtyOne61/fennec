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

/// Where a `call` instruction leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// `call rel32`: the function's address.
    Direct(u64),
    /// `call [rip+rel32]` (an imported function): the address of the
    /// pointer to the function.
    Indirect(u64),
}

/// A `call` instruction found in machine code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Call {
    /// Address of the instruction.
    pub at: u64,
    /// Address it returns to.
    pub returns_to: u64,
    pub target: Target,
}

/// The x64 calls in `code`, which ends at address `end`, last one first.
/// Every byte is tried as the start of an instruction, so some of them may
/// not be calls: the caller checks that they lead to a function. Calls
/// through a register or a virtual table are not seen.
pub fn calls_before(code: &[u8], end: u64) -> impl Iterator<Item = Call> + '_ {
    let start = end.wrapping_sub(code.len() as u64);
    (0..code.len()).rev().filter_map(move |i| {
        let (target, opcode_len): (fn(u64) -> Target, usize) = match code[i..] {
            [0xE8, ..] => (Target::Direct, 1),
            [0xFF, 0x15, ..] => (Target::Indirect, 2),
            _ => return None,
        };
        let next = i + opcode_len + 4;
        let rel = code.get(i + opcode_len..next)?;
        let rel = i32::from_le_bytes(rel.try_into().ok()?);
        let returns_to = start.wrapping_add(next as u64);
        Some(Call {
            at: start.wrapping_add(i as u64),
            returns_to,
            target: target(returns_to.wrapping_add_signed(rel.into())),
        })
    })
}

/// Whether `function` (`Module!Name`) may run between an assertion's call
/// and its break: it destroys the arguments (`FString`) of the assertion.
pub fn destroys_arguments(function: &str) -> bool {
    let name = function_of(function);
    name.contains("::~") || name.ends_with("FMemory::Free")
}

/// What Unreal called before a debug break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakCause {
    /// `ensure`, `ensureAlways`, `ensureMsgf`, `ensureAlwaysMsgf`.
    Ensure,
    /// `check`, `checkf`, `verify`, a Fatal log, `UE_DEBUG_BREAK`.
    Other,
}

/// The cause of a debug break that follows a call to `function`
/// (`Module!Name`), or `None` when that call says nothing about it.
pub fn break_cause(function: &str) -> Option<BreakCause> {
    let name = function_of(function);
    let is = |f: &str| name == f || name.ends_with(&format!("::{f}"));
    if is("UE::Assert::Private::ExecCheckImplInternal") || is("UE::Assert::Private::EnsureFailed") {
        Some(BreakCause::Ensure)
    } else if name.contains("FDebug::CheckVerifyFailed") || is("IsDebuggerPresent") {
        Some(BreakCause::Other)
    } else {
        None
    }
}

/// Whether `top` is a lambda called by the function that defines it.
pub fn is_own_lambda(top: &str, caller: &str) -> bool {
    lambda_owner(function_of(top))
        .is_some_and(|owner| !owner.is_empty() && function_of(caller) == owner)
}

/// Whether a debug break comes from an Unreal `ensure`, from the names of
/// the top frames of the stopped thread (`Module!Name+0x...`, top first).
///
/// Only for the engines whose assertions make no call [`break_cause`] knows
/// (before `UE::Assert::Private`): there `ensure` breaks inside a lambda of
/// its own, called by `DispatchCheckVerify` or by the function the `ensure`
/// is in, and `check` breaks in the function itself.
pub fn is_ensure_break(frames: &[&str]) -> bool {
    let [top, caller, ..] = frames else {
        return false;
    };
    is_own_lambda(top, caller)
        || (lambda_owner(function_of(top)).is_some()
            && function_of(caller).contains("DispatchCheckVerify"))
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
    fn calls_are_read_backwards_from_the_break() {
        // call [rip+0x10]; test al,al; call -0x20; nop
        let code = [
            0xFF, 0x15, 0x10, 0, 0, 0, 0x84, 0xC0, 0xE8, 0xE0, 0xFF, 0xFF, 0xFF, 0x90,
        ];
        let calls: Vec<Call> = calls_before(&code, 0x100E).collect();
        let call = |at, returns_to, target| Call {
            at,
            returns_to,
            target,
        };
        assert_eq!(
            calls,
            [
                call(0x1008, 0x100D, Target::Direct(0xFED)),
                call(0x1000, 0x1006, Target::Indirect(0x1016)),
            ]
        );
        // Cut before its operand's end: not a call.
        assert_eq!(calls_before(&code[..5], 0x1005).count(), 0);
        assert_eq!(calls_before(&[], 0x1000).count(), 0);
    }

    #[test]
    fn only_the_destruction_of_arguments_may_follow_an_assertion() {
        for name in [
            "UnrealEditor_Powerz!TArray<wchar_t,TSizedDefaultAllocator<32> >::~TArray<wchar_t,TSizedDefaultAllocator<32> >",
            "UnrealEditor_Core!FMemory::Free",
        ] {
            assert!(destroys_arguments(name), "{name}");
        }
        assert!(!destroys_arguments("Game!AFoo::Bar"));
        assert!(!destroys_arguments("Game!AFoo::Free"));
    }

    #[test]
    fn the_function_called_before_a_break_says_its_cause() {
        let cause = |name| break_cause(name);
        for ensure in [
            "UnrealEditor_Core!UE::Assert::Private::ExecCheckImplInternal",
            "UnrealEditor_Core!UE::Assert::Private::EnsureFailed",
        ] {
            assert_eq!(cause(ensure), Some(BreakCause::Ensure), "{ensure}");
        }
        for other in [
            "UnrealEditor_Core!FDebug::CheckVerifyFailedImpl2",
            "UnrealEditor_Core!FWindowsPlatformMisc::IsDebuggerPresent",
            "KERNELBASE!IsDebuggerPresent",
        ] {
            assert_eq!(cause(other), Some(BreakCause::Other), "{other}");
        }
        assert_eq!(cause("UnrealEditor_Core!FMemory::Free"), None);
        assert_eq!(cause(""), None);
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
