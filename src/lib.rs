#![doc = include_str!("../README.md")]
#![no_std]

extern crate alloc;

use alloc::{string::String, vec::Vec};

/// Formatting options.
#[derive(Clone, Copy)]
pub struct Options {
    /// The amount to indent by when not aligning to the previous line
    /// or applying custom indentation of special forms.
    pub default_indentation: usize,
}

/// A Lisp formatter with an imperative API,
/// accepting input in the form of individual tokens.
pub struct Formatter {
    output: String,
    options: Options,
    state: State,
    levels: Vec<Level>,
    x: usize,
}

impl Formatter {
    /// Creates a [`Formatter`] with the given formatting options.
    /// Emit tokens and call [`finish`] to get the formatted output.
    ///
    /// [`finish`]: [`Formatter::finish`]
    #[must_use]
    pub const fn new(options: Options) -> Self {
        Self {
            output: String::new(),
            options,
            state: State::Start,
            levels: Vec::new(),
            x: 0,
        }
    }

    /// Emits an [`Atom`].
    pub fn atom(&mut self, atom: Atom) {
        debug_assert!(!atom.text.contains('\n'));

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
                #[expect(clippy::missing_panics_doc, reason = "should never panic")]
                let level = self
                    .levels
                    .last_mut()
                    .expect("a level is pushed when state is set to `LParen`")
                    .x;
                let x = atom
                    .custom_indentation
                    .map_or_else(|| level + 1 + atom.width, |custom| level - 1 + custom);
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
        self.output.push_str(atom.text);
        self.x += atom.width;
    }

    /// Emits an opening parenthesis.
    pub fn lparen(&mut self) {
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
            _ => self.options.default_indentation,
        };
        self.levels.push(Level {
            x: self.x + indentation,
            is_operator: false,
        });
        self.output.push('(');
        self.state = State::LParen;
        self.x += 1;
    }

    /// Emits a closing parenthesis.
    pub fn rparen(&mut self) {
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

    /// Emits a [`PrefixOperator`].
    pub fn prefix_operator(&mut self, op: PrefixOperator) {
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

        self.output.push_str(op.text);
        self.state = State::PrefixOperator;
        self.x += op.width;
        let _: Option<Level> = self.levels.pop_if(|it| it.is_operator);
        self.levels.push(Level {
            x: self.x,
            is_operator: true,
        });
    }

    /// Emits a newline.
    /// Leading newlines are removed.
    /// Repeated newlines are collapsed such that there are no consecutive empty lines.
    /// Non-empty outputs always end with a single newline.
    pub fn newline(&mut self) {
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

    /// Emits a line comment, including a trailing newline.
    /// Embedded newlines are not allowed.
    /// The caller must, however, supply the comment syntax.
    ///
    /// ```ignore
    /// // Wrong
    /// formatter.comment("This is a comment\nThis is another comment");
    ///
    /// // Wrong
    /// formatter.comment("; This is a comment\n");
    /// formatter.comment("; This is another comment\n");
    ///
    /// // Correct
    /// formatter.comment("; This is a comment");
    /// formatter.comment("; This is another comment");
    /// ```
    pub fn comment(&mut self, comment: &str) {
        debug_assert!(!comment.contains('\n'));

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

    /// Gets the formatted output.
    /// Call this when you've finished emitting tokens.
    #[must_use]
    pub fn finish(mut self) -> String {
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

/// A primitive Lisp value, such as a symbol, number or string literal.
#[derive(Clone, Copy)]
pub struct Atom<'src> {
    /// The text of the atom. This must not contain newlines.
    pub text: &'src str,
    /// The width of the atom when displayed with a monospace font.
    pub width: usize,
    /// How much to indent the rest of a list when this is used as the head.
    /// Mainly useful for special forms.
    ///
    /// ```lisp
    /// (long-name arg-1
    ///   less-indented-arg-2)
    /// ```
    pub custom_indentation: Option<usize>,
}

/// A prefix operator, usually for quoting or unquoting.
#[derive(Clone, Copy)]
pub struct PrefixOperator<'src> {
    /// The text of the operator,
    /// for example `'` for the usual quote operator.
    pub text: &'src str,
    /// The width of the operator when displayed with a monospace font.
    pub width: usize,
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
