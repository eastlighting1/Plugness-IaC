//! Shared scanner-input/node fuel. Exhaustion is sticky and never panics.
//! A scanner receives EOF on exhaustion; its caller must prefer this error over
//! any resulting incomplete-input diagnostic. This meters actual UTF-8 input
//! bytes delivered to the scanner, including lookahead, not token positions.
use std::{cell::Cell, rc::Rc, str::Chars};

pub struct Budget {
    limit: usize,
    spent: Cell<usize>,
    exhausted: Cell<bool>,
}
impl Budget {
    pub fn new(limit: usize) -> Rc<Self> {
        Rc::new(Self {
            limit,
            spent: Cell::new(0),
            exhausted: Cell::new(false),
        })
    }
    pub fn charge(&self, amount: usize) -> bool {
        if self.exhausted.get() {
            return false;
        }
        match self.spent.get().checked_add(amount) {
            Some(next) if next <= self.limit => {
                self.spent.set(next);
                true
            }
            _ => {
                self.exhausted.set(true);
                false
            }
        }
    }
    pub fn exhausted(&self) -> bool {
        self.exhausted.get()
    }
    pub fn spent(&self) -> usize {
        self.spent.get()
    }
    pub fn limit(&self) -> usize {
        self.limit
    }
}

pub struct MeteredChars<'a> {
    chars: Chars<'a>,
    budget: Rc<Budget>,
    ended: bool,
}
impl<'a> MeteredChars<'a> {
    pub fn new(source: &'a str, budget: Rc<Budget>) -> Self {
        Self {
            chars: source.chars(),
            budget,
            ended: false,
        }
    }
}
impl Iterator for MeteredChars<'_> {
    type Item = char;
    fn next(&mut self) -> Option<char> {
        if self.ended || self.budget.exhausted() {
            return None;
        }
        match self.chars.next() {
            Some(ch) if self.budget.charge(ch.len_utf8()) => Some(ch),
            _ => {
                self.ended = true;
                None
            }
        }
    }
}
impl std::iter::FusedIterator for MeteredChars<'_> {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf8_bytes_nodes_and_sticky_exhaustion_share_one_counter() {
        let budget = Budget::new(4);
        let mut chars = MeteredChars::new("éaz", budget.clone());
        assert_eq!(chars.next(), Some('é'));
        assert_eq!(budget.spent(), 2);
        assert!(budget.charge(1));
        assert_eq!(chars.next(), Some('a'));
        assert_eq!(chars.next(), None);
        assert!(budget.exhausted());
        assert_eq!(chars.next(), None);
        assert!(!budget.charge(0));
        assert_eq!(budget.spent(), budget.limit());
    }
}
