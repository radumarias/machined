//! The switches for new behavior on one running node: rules F1, F2, F5 and F7.
//!
//! They are only in memory, so a restart switches everything off (F1). `node` reads the lines
//! that change them, and asks `is_on` before it does something that has a new way.

/// Every flag that exists, by the name that a person writes. None at the moment.
pub const NAMES: [&str; 0] = [];

/// No flag has this name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unknown;

/// Each flag and whether it is on, sorted by name.
#[derive(Debug)]
pub struct Flags(Vec<(&'static str, bool)>);

impl Default for Flags {
    fn default() -> Self {
        Self::new()
    }
}

impl Flags {
    pub fn new() -> Self {
        Self::made_up(&NAMES)
    }

    /// Only for tests: `minikv` itself never calls it with other names.
    // rule: F1 v1
    pub fn made_up(names: &[&'static str]) -> Self {
        let mut flags: Vec<_> = names.iter().map(|name| (*name, false)).collect();
        flags.sort_unstable();
        Flags(flags)
    }

    // rule: F2 v1, F7 v1
    pub fn switch(&mut self, name: &str, on: bool) -> Result<(), Unknown> {
        let flag = self.0.iter_mut().find(|(known, _)| *known == name).ok_or(Unknown)?;
        flag.1 = on;
        Ok(())
    }

    pub fn is_on(&self, name: &str) -> bool {
        self.0.contains(&(name, true))
    }

    // rule: F5 v2
    pub fn list(&self) -> Vec<(&'static str, bool)> {
        self.0.clone()
    }
}
