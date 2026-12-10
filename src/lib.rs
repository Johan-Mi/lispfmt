#![doc = include_str!("../README.md")]
#![no_std]

extern crate alloc;

use alloc::{string::String, vec::Vec};
use core::fmt::{Display, Error, Write as _};

/// A primitive Lisp value.
pub trait Atom: Display {
    /// The width of the [`Atom`] when displayed with a monospace font.
    fn width(&self) -> usize;

    /// How much to indent the rest of the list when this is used as the head.
    /// Mainly useful for special forms.
    ///
    /// ```lisp
    /// (long-name arg-1
    ///   less-indented-arg2)
    /// ```
    fn custom_indentation(&self) -> Option<usize>;
}

/// The smallest unit of Lisp syntax.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Token<'src, A> {
    /// An [`Atom`].
    Atom(A),
    /// An opening parenthesis.
    LParen,
    /// A closing parenthesis.
    RParen,
    /// A prefix operator, usually for quoting or unquoting. The width of this
    /// must equal the number of bytes, which is true for all printable ASCII
    /// characters.
    PrefixOperator(&'src str),
    /// An explicit line break.
    NewLine,
    /// A line comment with an implicit line break after it. Embedded line
    /// breaks are not allowed.
    Comment(&'src str),
}

/// Formats a [`Token`] stream, producing a [`String`].
///
/// # Errors
///
/// This function returns an error if it fails to display any of the [`Atom`]s.
pub fn format<A: Atom>(
    tokens: &mut dyn Iterator<Item = Token<A>>,
    default_indentation: usize,
) -> Result<String, Error> {
    let mut formatter = Formatter::new(default_indentation);

    for token in tokens {
        match token {
            Token::Atom(atom) => formatter.atom(&atom)?,
            Token::LParen => formatter.lparen(),
            Token::RParen => formatter.rparen(),
            Token::PrefixOperator(op) => formatter.prefix_operator(op),
            Token::NewLine => formatter.newline(),
            Token::Comment(comment) => formatter.comment(comment),
        }
    }

    Ok(formatter.finish())
}

struct Formatter {
    output: String,
    default_indentation: usize,
    state: State,
    levels: Vec<Level>,
    x: usize,
}

impl Formatter {
    const fn new(default_indentation: usize) -> Self {
        Self {
            output: String::new(),
            default_indentation,
            state: State::Start,
            levels: Vec::new(),
            x: 0,
        }
    }

    fn atom(&mut self, atom: &impl Atom) -> Result<(), Error> {
        let width = atom.width();

        match self.state {
            State::Start | State::PrefixOperator => self.state = State::Normal,
            State::Normal => {
                self.output.push(' ');
                self.state = State::Normal;
            }
            State::FirstAtom { x } => {
                self.set_level(x);
                self.output.push(' ');
                self.state = State::Normal;
            }
            State::LParen => {
                let level = self
                    .levels
                    .last_mut()
                    .expect("a level is pushed when state is set to `LParen`")
                    .x;
                let x = atom
                    .custom_indentation()
                    .map_or_else(|| level + 1 + width, |custom| level - 1 + custom);
                self.state = State::FirstAtom { x };
            }
            State::Comment | State::SingleNewline => {
                self.indent();
                self.state = State::Normal;
            }
            State::DoubleNewline | State::NewlineAfterComment => {
                self.output.push('\n');
                self.indent();
                self.state = State::Normal;
            }
        }

        let _: Option<Level> = self.levels.pop_if(|it| it.is_operator);
        write!(self.output, "{atom}")?;
        self.x += width;

        Ok(())
    }

    fn lparen(&mut self) {
        match self.state {
            State::Start | State::LParen | State::PrefixOperator => {}
            State::Normal => self.output.push(' '),
            State::FirstAtom { x } => {
                self.set_level(x);
                self.output.push(' ');
            }
            State::Comment | State::SingleNewline => self.indent(),
            State::DoubleNewline | State::NewlineAfterComment => {
                self.output.push('\n');
                self.indent();
            }
        }

        let indentation = match self.state {
            State::LParen => 1,
            _ => self.default_indentation,
        };
        self.levels.push(Level {
            x: self.x + indentation,
            is_operator: false,
        });
        self.output.push('(');
        self.state = State::LParen;
        self.x += 1;
    }

    fn rparen(&mut self) {
        let _: Option<Level> = self.levels.pop();
        let _: Option<Level> = self.levels.pop_if(|it| it.is_operator);

        match self.state {
            State::Start
            | State::Normal
            | State::FirstAtom { .. }
            | State::LParen
            | State::PrefixOperator => {}
            State::Comment
            | State::SingleNewline
            | State::DoubleNewline
            | State::NewlineAfterComment => self.indent(),
        }

        self.output.push(')');
        self.state = State::Normal;
        self.x += 1;
    }

    fn prefix_operator(&mut self, op: &str) {
        match self.state {
            State::Start | State::LParen | State::PrefixOperator => {}
            State::Normal => self.output.push(' '),
            State::FirstAtom { x } => {
                self.set_level(x);
                self.output.push(' ');
            }
            State::Comment | State::SingleNewline => self.indent(),
            State::DoubleNewline | State::NewlineAfterComment => {
                self.output.push('\n');
                self.indent();
            }
        }

        self.output.push_str(op);
        self.state = State::PrefixOperator;
        self.x += op.len();
        let _: Option<Level> = self.levels.pop_if(|it| it.is_operator);
        self.levels.push(Level {
            x: self.x,
            is_operator: true,
        });
    }

    fn newline(&mut self) {
        match self.state {
            State::Start
            | State::DoubleNewline
            | State::NewlineAfterComment
            | State::PrefixOperator => {
                // Start: prevent leading newlines.
                // DoubleNewline, NewlineAfterComment: prevent triple newlines.
                // PrefixOperator: don't orphan the operator.
            }
            State::Normal | State::FirstAtom { .. } | State::LParen => {
                self.output.push('\n');
                self.state = State::SingleNewline;
            }
            State::Comment => self.state = State::NewlineAfterComment,
            State::SingleNewline => self.state = State::DoubleNewline,
        }
    }

    fn comment(&mut self, comment: &str) {
        match self.state {
            State::Start => {}
            State::Normal | State::FirstAtom { .. } | State::LParen | State::PrefixOperator => {
                self.output.push(' ');
            }
            State::Comment | State::SingleNewline => self.indent(),
            State::DoubleNewline | State::NewlineAfterComment => {
                self.output.push('\n');
                self.indent();
            }
        }

        self.output.push_str(comment);
        self.output.push('\n');
        self.state = State::Comment;
    }

    fn indent(&mut self) {
        self.x = self.levels.last().map_or_default(|it| it.x);
        self.output.extend(core::iter::repeat_n(' ', self.x));
    }

    fn set_level(&mut self, x: usize) {
        self.levels
            .last_mut()
            .expect("a level is pushed when state is set to `LParen`")
            .x = x;
    }

    fn finish(mut self) -> String {
        match self.state {
            State::Normal | State::FirstAtom { .. } | State::LParen | State::PrefixOperator => {
                self.output.push('\n');
            }
            State::Start
            | State::Comment
            | State::SingleNewline
            | State::DoubleNewline
            | State::NewlineAfterComment => {}
        }

        self.output
    }
}

enum State {
    /// No tokens have been emitted yet.
    Start,
    Normal,
    /// An atom was emitted as the first item of a list,
    /// meaning that the next token decides whether
    /// it will modify the indentation level.
    FirstAtom {
        x: usize,
    },
    /// An opening parenthesis was emitted,
    /// creating a new indentation level.
    LParen,
    /// A prefix operator was emitted.
    PrefixOperator,
    /// A comment was emitted,
    /// including the trailing newline.
    Comment,
    /// A single newline was emitted.
    SingleNewline,
    /// A double newline was requested,
    /// but only one newline has been emitted.
    DoubleNewline,
    /// Another newline was requested after a comment,
    /// but has not been emitted yet.
    NewlineAfterComment,
}

struct Level {
    x: usize,
    is_operator: bool,
}
