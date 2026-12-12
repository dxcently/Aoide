//! The network caller: who a call that arrived over a network door acts for.
//!
//! A network door (the MCP HTTP door) authenticates its caller before it
//! dispatches, then runs the one command inside [`with_net_caller`]. A command
//! that asks who is calling (`aoide-channels`' `caller`) reads [`net_caller`]
//! first, so a call over the wire acts as the token's agent and person. Nothing
//! else reads the slot, and it is empty outside that one dispatch.

use std::cell::RefCell;

/// Whether the network caller is an agent session or a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetKind {
    Agent,
    Person,
}

/// The identity a network call acts as. For a person, `agent` and `person`
/// are both the person's own id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetCaller {
    pub agent: String,
    pub person: String,
    pub kind: NetKind,
}

thread_local! {
    static NET_CALLER: RefCell<Option<NetCaller>> = const { RefCell::new(None) };
}

/// Restores the slot's previous value on drop, so a panic inside `f` cannot
/// leave a caller behind for the next dispatch on this thread.
struct Restore(Option<NetCaller>);

impl Drop for Restore {
    fn drop(&mut self) {
        NET_CALLER.with(|slot| *slot.borrow_mut() = self.0.take());
    }
}

/// Run `f` with `c` as the network caller, then clear it, also when `f` panics.
pub fn with_net_caller<R>(c: NetCaller, f: impl FnOnce() -> R) -> R {
    let previous = NET_CALLER.with(|slot| slot.borrow_mut().replace(c));
    let _restore = Restore(previous);
    f()
}

/// The network caller of the dispatch running on this thread, if any.
pub fn net_caller() -> Option<NetCaller> {
    NET_CALLER.with(|slot| slot.borrow().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent() -> NetCaller {
        NetCaller { agent: "claude-7".into(), person: "ana".into(), kind: NetKind::Agent }
    }

    #[test]
    fn with_net_caller_sets_the_caller_for_f_and_clears_it_after() {
        assert_eq!(net_caller(), None);
        let seen = with_net_caller(agent(), net_caller);
        assert_eq!(seen, Some(agent()));
        assert_eq!(net_caller(), None, "cleared once f returns");
    }

    #[test]
    fn with_net_caller_clears_the_caller_when_f_panics() {
        let r = std::panic::catch_unwind(|| with_net_caller(agent(), || panic!("boom")));
        assert!(r.is_err());
        assert_eq!(net_caller(), None, "cleared after a panic");
    }
}
