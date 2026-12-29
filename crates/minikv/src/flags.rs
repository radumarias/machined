//! The switches for new behavior on one running node.
//!
//! They are only in memory, so a restart switches everything off. `node` reads the lines
//! that change them and tells each part what is on.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    /// a leader sends each entry once.
    NewSend,
}

/// Every flag that exists, by the name that a person writes.
const FLAGS: [(&str, Flag); 1] = [("new-send", Flag::NewSend)];

/// No flag has this name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unknown;

#[derive(Debug, Default)]
pub struct Flags {
    on: Vec<Flag>,
}

impl Flags {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn switch(&mut self, name: &str, on: bool) -> Result<(), Unknown> {
        let (_, flag) = FLAGS.into_iter().find(|(known, _)| *known == name).ok_or(Unknown)?;
        self.on.retain(|other| *other != flag);
        if on {
            self.on.push(flag);
        }
        Ok(())
    }

    pub fn is_on(&self, flag: Flag) -> bool {
        self.on.contains(&flag)
    }

    /// Sorted by name.
    pub fn list(&self) -> Vec<(&'static str, bool)> {
        let mut list: Vec<_> = FLAGS.iter().map(|(name, flag)| (*name, self.is_on(*flag))).collect();
        list.sort_unstable();
        list
    }
}
