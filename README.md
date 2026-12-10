# lispfmt

Lisp formatting as a library.

## Usage

- Create an instance of `Formatter` with whatever formatting options you want.
- Call its various methods to emit tokens.
- Call `formatter.finish()` to get the formatted output.

## Technical details

`lispfmt` is `no_std`-compatible, requiring only an allocator. Since it consumes
tokens and not syntax trees, it does not rely on recursion and can therefore
handle pathological inputs.
