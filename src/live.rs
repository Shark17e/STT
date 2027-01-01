//! Dettatura live stile Telegram: il testo provvisorio viene scritto nella casella attiva e
//! corretto sul posto (Backspace + riscrittura) a ogni revisione del modello.

use tinyasr::{Event, Word};

/// Modifica da applicare alla casella di testo: cancella `backspaces` caratteri in coda e scrive `text`.
#[derive(Debug, Default, PartialEq, Eq, Clone)]
pub struct Edit {
    pub backspaces: usize,
    pub text: String,
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        self.backspaces == 0 && self.text.is_empty()
    }
}

/// Unisce le parole come le mostra TinyASR: spazio tra le parole salvo `join`.
/// Con `prepend = true` la prima parola si attacca a un testo già presente (con spazio).
pub fn join_words<'a>(words: impl Iterator<Item = &'a Word>, prepend: bool) -> String {
    let mut text = String::new();
    let mut has_prev = prepend;
    for w in words {
        if has_prev && !w.join {
            text.push(' ');
        }
        has_prev = true;
        text.push_str(&w.text);
    }
    text
}

fn diff(old: &str, new: &str) -> Edit {
    let a: Vec<char> = old.chars().collect();
    let b: Vec<char> = new.chars().collect();
    let mut p = 0;
    while p < a.len() && p < b.len() && a[p] == b[p] {
        p += 1;
    }
    Edit {
        backspaces: a.len() - p,
        text: b[p..].iter().collect(),
    }
}

/// Tiene traccia di cosa è già stato scritto nella casella: `permanent` = parole finalizzate,
/// `provisional` = testo provvisorio che può ancora cambiare.
pub struct LiveTyper {
    permanent: String,
    provisional: String,
}

impl LiveTyper {
    pub fn new() -> Self {
        LiveTyper {
            permanent: String::new(),
            provisional: String::new(),
        }
    }

    /// Traduce un evento dello streaming in una modifica alla casella di testo.
    pub fn on_event(&mut self, ev: &Event) -> Option<Edit> {
        match ev {
            Event::Partial { open, tail } => {
                let desired = join_words(open.iter().chain(tail.iter()), !self.permanent.is_empty());
                let edit = diff(&self.provisional, &desired);
                self.provisional = desired;
                Some(edit)
            }
            Event::Commit(words) => {
                let final_part = join_words(words.iter(), !self.permanent.is_empty());
                let edit = diff(&self.provisional, &final_part);
                self.permanent.push_str(&final_part);
                self.provisional.clear();
                Some(edit)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str) -> Word {
        Word { text: text.into(), start: 0.0, end: 0.0, join: false }
    }

    /// Simula una casella di testo applicando le modifiche.
    fn apply(cell: &mut String, edit: &Edit) {
        for _ in 0..edit.backspaces {
            cell.pop();
        }
        cell.push_str(&edit.text);
    }

    #[test]
    fn join_words_spacing() {
        let words = vec![w("Ciao"), w("come"), w("stai")];
        assert_eq!(join_words(words.iter(), false), "Ciao come stai");
        assert_eq!(join_words(words.iter(), true), " Ciao come stai");
        assert_eq!(join_words([].iter(), true), "");
        let mut no_space = w("?");
        no_space.join = true;
        assert_eq!(join_words([w("stai"), no_space].iter(), false), "stai?");
    }

    #[test]
    fn partial_revisions_are_replaced_in_place() {
        let mut t = LiveTyper::new();
        let mut cell = String::new();
        // prima bozza
        let e = t.on_event(&Event::Partial { open: vec![w("Ciao")], tail: vec![w("come")] }).unwrap();
        assert_eq!(e, Edit { backspaces: 0, text: "Ciao come".into() });
        apply(&mut cell, &e);
        // il modello estende la coda
        let e = t.on_event(&Event::Partial { open: vec![w("Ciao")], tail: vec![w("come"), w("va")] }).unwrap();
        assert_eq!(e, Edit { backspaces: 0, text: " va".into() });
        apply(&mut cell, &e);
        // il modello corregge una parola già mostrata
        let e = t.on_event(&Event::Partial { open: vec![w("Ciao")], tail: vec![w("cosa"), w("va")] }).unwrap();
        assert_eq!(cell, "Ciao come va");
        apply(&mut cell, &e);
        assert_eq!(cell, "Ciao cosa va");
        assert_eq!(e, Edit { backspaces: 5, text: "sa va".into() });
    }

    #[test]
    fn commit_then_new_sentence() {
        let mut t = LiveTyper::new();
        let mut cell = String::new();
        for ev in [
            Event::Partial { open: vec![w("Ciao")], tail: vec![w("cosa")] },
            Event::Commit(vec![w("Ciao"), w("casa")]),
            Event::Partial { open: vec![w("come"), w("va")], tail: vec![] },
            Event::Partial { open: vec![w("Come"), w("va?")], tail: vec![] },
            Event::Commit(vec![w("Come"), w("va?")]),
        ] {
            if let Some(e) = t.on_event(&ev) {
                apply(&mut cell, &e);
            }
        }
        assert_eq!(cell, "Ciao casa Come va?");
    }
}
