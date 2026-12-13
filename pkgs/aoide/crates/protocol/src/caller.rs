//! The network caller: who a call that arrived over a network door acts for.
//!
//! A network door (the MCP HTTP door) authenticates its caller before it
//! dispatches, then runs the one command inside [`with_net_caller`]. Three
//! readers read the slot: `aoide-channels`' `caller`, so a call over the wire
//! acts as the token's agent and person; the CLI's audit line, which names that
//! agent and person; and the gate in `Command::check`, which refuses a command
//! whose [`Level`] the caller does not hold. The slot is empty outside that one
//! dispatch.

use std::cell::RefCell;

use serde::{Deserialize, Serialize};

/// Whether the network caller is an agent session or a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetKind {
    Agent,
    Person,
}

/// How much a network caller may do, lowest first. A held level defaults to
/// [`Level::floor`]; a level a command requires defaults to admin, so both
/// directions fail closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    ReadOnly,
    Member,
    Admin,
}

impl Level {
    pub const NAMES: &'static [&'static str] = &["read-only", "member", "admin"];

    pub fn as_str(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    pub fn parse(s: &str) -> Option<Level> {
        match s {
            "read-only" => Some(Level::ReadOnly),
            "member" => Some(Level::Member),
            "admin" => Some(Level::Admin),
            _ => None,
        }
    }

    /// The level a holder has when nothing was recorded for it.
    pub fn floor() -> Level {
        Level::ReadOnly
    }

    pub fn is_admin(&self) -> bool {
        *self == Level::Admin
    }
}

/// The identity a network call acts as. For a person, `agent` and `person`
/// are both the person's own id. `grant`, `ceiling` and `clearance` are the
/// three layers [`NetCaller::level`] meets; a person's call reads only
/// `clearance`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetCaller {
    pub agent: String,
    pub person: String,
    pub kind: NetKind,
    pub grant: Level,
    pub ceiling: Level,
    pub clearance: Level,
}

impl NetCaller {
    /// The effective level: the only place the three layers meet.
    pub fn level(&self) -> Level {
        match self.kind {
            NetKind::Agent => self.grant.min(self.ceiling).min(self.clearance),
            NetKind::Person => self.clearance,
        }
    }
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
        NetCaller {
            agent: "claude-7".into(),
            person: "ana".into(),
            kind: NetKind::Agent,
            grant: Level::Admin,
            ceiling: Level::Admin,
            clearance: Level::Admin,
        }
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

    /// One case per binding layer: each of the three lowers the level alone.
    #[test]
    fn an_agent_holds_the_lowest_of_grant_ceiling_and_clearance() {
        let level = |grant, ceiling, clearance| NetCaller { grant, ceiling, clearance, ..agent() }.level();
        assert_eq!(level(Level::Admin, Level::Admin, Level::Admin), Level::Admin);
        assert_eq!(level(Level::Member, Level::Admin, Level::Admin), Level::Member, "the grant binds");
        assert_eq!(level(Level::Admin, Level::Member, Level::Admin), Level::Member, "the ceiling binds");
        assert_eq!(level(Level::Admin, Level::Admin, Level::Member), Level::Member, "the clearance binds");
        assert_eq!(level(Level::Admin, Level::ReadOnly, Level::Admin), Level::ReadOnly, "the ceiling binds low");
    }

    #[test]
    fn a_person_holds_the_clearance_whatever_the_grant_and_ceiling() {
        let person = NetCaller {
            agent: "ana".into(),
            person: "ana".into(),
            kind: NetKind::Person,
            grant: Level::ReadOnly,
            ceiling: Level::ReadOnly,
            clearance: Level::Admin,
        };
        assert_eq!(person.level(), Level::Admin);
    }

    #[test]
    fn level_names_round_trip_and_order() {
        for (level, name) in [(Level::ReadOnly, "read-only"), (Level::Member, "member"), (Level::Admin, "admin")] {
            assert_eq!(level.as_str(), name);
            assert_eq!(Level::parse(name), Some(level));
            assert_eq!(serde_json::to_string(&level).unwrap(), format!("\"{name}\""));
        }
        assert_eq!(Level::parse("Admin"), None, "exact match only");
        assert!(Level::ReadOnly < Level::Member && Level::Member < Level::Admin);
        assert_eq!(Level::floor(), Level::ReadOnly);
        assert!(Level::Admin.is_admin() && !Level::Member.is_admin());
    }
}
