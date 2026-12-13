//! Expressions: the code inside `[[ … ]]` and the first parameter of `eval`.
//!
//! TextForge evaluates them with the `evalexpr` crate. This module splits an
//! expression into tokens with their byte ranges and knows what each
//! function and operator does, so the editor can explain any point of it.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprTokenKind {
    /// A variable or built-in read (`count`, `__LINES__`).
    Variable,
    /// A function call name (`len`, `str::to_uppercase`).
    Function,
    Number,
    Text,
    Boolean,
    Operator,
    /// `(`, `)`.
    Paren,
}

#[derive(Debug, Clone)]
pub struct ExprToken {
    pub kind: ExprTokenKind,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

const OPERATORS: &[&str] = &[
    "&&=", "||=", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "%=", "^=", "+", "-",
    "*", "/", "%", "^", "<", ">", "!", "=", ";", ",",
];

/// Tokenizes `src`; ranges are relative to `src`.
pub fn tokenize(src: &str) -> Vec<ExprToken> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let push = |out: &mut Vec<ExprToken>, kind, s: usize, e: usize| {
        out.push(ExprToken {
            kind,
            start: s,
            end: e,
            text: src[s..e].to_string(),
        })
    };
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'"' || c == b'\'' {
            let s = i;
            i += 1;
            while i < bytes.len() && bytes[i] != c {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(bytes.len());
            push(&mut out, ExprTokenKind::Text, s, i);
        } else if c.is_ascii_digit() {
            let s = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            push(&mut out, ExprTokenKind::Number, s, i);
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let s = i;
            loop {
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                // Namespaced functions: `str::trim`, `math::pow`.
                if src[i..].starts_with("::")
                    && bytes
                        .get(i + 2)
                        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
                {
                    i += 2;
                } else {
                    break;
                }
            }
            let word = &src[s..i];
            let kind = if matches!(word, "true" | "false") {
                ExprTokenKind::Boolean
            } else if src[i..].trim_start().starts_with('(') || word.contains("::") {
                ExprTokenKind::Function
            } else {
                ExprTokenKind::Variable
            };
            push(&mut out, kind, s, i);
        } else if c == b'(' || c == b')' {
            push(&mut out, ExprTokenKind::Paren, i, i + 1);
            i += 1;
        } else if let Some(op) = OPERATORS.iter().find(|op| src[i..].starts_with(**op)) {
            push(&mut out, ExprTokenKind::Operator, i, i + op.len());
            i += op.len();
        } else {
            // Any other character (non-ASCII text outside quotes): skip it.
            i += src[i..].chars().next().map(char::len_utf8).unwrap_or(1);
        }
    }
    out
}

/// What a function of the expression language does.
pub fn function_doc(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "len" => (
            "len(value)",
            "Length of a text (in characters) or of a tuple.",
        ),
        "min" => ("min(a, b, …)", "The smallest of the numbers."),
        "max" => ("max(a, b, …)", "The largest of the numbers."),
        "floor" => ("floor(x)", "Rounds down to an integer."),
        "round" => ("round(x)", "Rounds to the nearest integer."),
        "ceil" => ("ceil(x)", "Rounds up to an integer."),
        "if" => (
            "if(condition, then, else)",
            "`then` when `condition` is true, `else` otherwise.",
        ),
        "contains" => (
            "contains(tuple, value)",
            "Whether the tuple contains `value`.",
        ),
        "contains_any" => (
            "contains_any(tuple, values)",
            "Whether the tuple contains any of `values`.",
        ),
        "typeof" => (
            "typeof(value)",
            "The type of the value as text: `string`, `int`, `float`, `boolean`, `tuple` or `empty`.",
        ),
        "random" => ("random()", "A random decimal number between 0 and 1."),
        "str::to_lowercase" => ("str::to_lowercase(text)", "The text in lowercase."),
        "str::to_uppercase" => ("str::to_uppercase(text)", "The text in uppercase."),
        "str::trim" => (
            "str::trim(text)",
            "The text without leading and trailing whitespace.",
        ),
        "str::from" => ("str::from(value)", "The value converted to text."),
        "str::substring" => (
            "str::substring(text, start, end)",
            "The characters `start..end` of the text (end excluded).",
        ),
        "str::regex_matches" => (
            "str::regex_matches(text, pattern)",
            "Whether the regular expression matches the text.",
        ),
        "str::regex_replace" => (
            "str::regex_replace(text, pattern, replacement)",
            "Replaces every match of the regular expression.",
        ),
        "math::abs" => ("math::abs(x)", "Absolute value."),
        "math::pow" => ("math::pow(base, exponent)", "`base` raised to `exponent`."),
        "math::sqrt" => ("math::sqrt(x)", "Square root."),
        "math::cbrt" => ("math::cbrt(x)", "Cube root."),
        "math::hypot" => ("math::hypot(x, y)", "Length of the hypotenuse: √(x² + y²)."),
        "math::ln" => ("math::ln(x)", "Natural logarithm."),
        "math::log" => ("math::log(x, base)", "Logarithm in the given base."),
        "math::log2" => ("math::log2(x)", "Base-2 logarithm."),
        "math::log10" => ("math::log10(x)", "Base-10 logarithm."),
        "math::exp" => ("math::exp(x)", "e raised to `x`."),
        "math::exp2" => ("math::exp2(x)", "2 raised to `x`."),
        "math::sin" | "math::cos" | "math::tan" | "math::asin" | "math::acos" | "math::atan"
        | "math::sinh" | "math::cosh" | "math::tanh" | "math::asinh" | "math::acosh"
        | "math::atanh" => ("math::<trig>(x)", "Trigonometric function, in radians."),
        "math::is_nan" | "math::is_finite" | "math::is_infinite" | "math::is_normal" => {
            ("math::is_*(x)", "Tests a property of a decimal number.")
        }
        "bitand" | "bitor" | "bitxor" => (
            "bitand/bitor/bitxor(a, b)",
            "Bitwise AND / OR / XOR of two integers.",
        ),
        "bitnot" => ("bitnot(a)", "Bitwise NOT of an integer."),
        "shl" | "shr" => (
            "shl/shr(a, n)",
            "Shifts the bits of `a` left / right by `n`.",
        ),
        _ => return None,
    })
}

pub fn operator_doc(op: &str) -> &'static str {
    match op {
        "+" => "Addition of numbers, or concatenation when one side is text.",
        "-" => "Subtraction, or negation in front of a number.",
        "*" => "Multiplication.",
        "/" => "Division (integer division when both sides are integers).",
        "%" => "Remainder of the integer division.",
        "^" => "Exponentiation.",
        "==" => "Equal to.",
        "!=" => "Not equal to.",
        "<" => "Less than.",
        ">" => "Greater than.",
        "<=" => "Less than or equal to.",
        ">=" => "Greater than or equal to.",
        "&&" => "Logical AND.",
        "||" => "Logical OR.",
        "!" => "Logical NOT.",
        "," => "Separates function arguments or the items of a tuple.",
        ";" => "Evaluates the left side, then returns the right side.",
        _ => {
            "Assignment operator: expressions cannot change TextForge variables; use `mutv` or `eval … in`."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes() {
        let kinds: Vec<_> = tokenize("str::trim(x) + len('a b') * __COUNTER__ >= 2")
            .into_iter()
            .map(|t| (t.kind, t.text))
            .collect();
        use ExprTokenKind::*;
        assert_eq!(
            kinds,
            [
                (Function, "str::trim".into()),
                (Paren, "(".into()),
                (Variable, "x".into()),
                (Paren, ")".into()),
                (Operator, "+".into()),
                (Function, "len".into()),
                (Paren, "(".into()),
                (Text, "'a b'".into()),
                (Paren, ")".into()),
                (Operator, "*".into()),
                (Variable, "__COUNTER__".into()),
                (Operator, ">=".into()),
                (Number, "2".into()),
            ]
        );
    }
}
