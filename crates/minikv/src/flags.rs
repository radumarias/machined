//! Stubs, until the tests are there.
pub const NAMES: [&str; 0] = [];
#[derive(Debug)]
pub struct Unknown;
#[derive(Debug, Default)]
pub struct Flags;
impl Flags {
    pub fn new() -> Self {
        Self
    }
    pub fn made_up(_names: &[&'static str]) -> Self {
        Self
    }
    pub fn switch(&mut self, _name: &str, _on: bool) -> Result<(), Unknown> {
        Err(Unknown)
    }
    pub fn is_on(&self, _name: &str) -> bool {
        false
    }
    pub fn list(&self) -> Vec<(&'static str, bool)> {
        vec![]
    }
}
