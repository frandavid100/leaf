//! What the equation window offers to insert, in both notations. `⬚` is a slot to fill in.

/// A structure, named for who hovers over it or listens to it.
#[derive(Clone, Copy, Debug)]
pub struct Structure {
    pub name: &'static str,
    pub latex: &'static str,
    pub unicode: &'static str,
}

pub enum Items {
    Structures(Vec<Structure>),
    /// Signs by groups, each with the name LaTeX gives it.
    Signs(&'static [&'static [&'static str]]),
}

pub struct Group {
    pub name: &'static str,
    /// LaTeX of what its button shows.
    pub face: &'static str,
    pub items: Items,
}

const fn of(name: &'static str, latex: &'static str, unicode: &'static str) -> Structure {
    Structure {
        name,
        latex,
        unicode,
    }
}

const GREEK: &[&[&str]] = &[
    &[
        "alpha",
        "beta",
        "gamma",
        "delta",
        "epsilon",
        "varepsilon",
        "zeta",
        "eta",
        "theta",
        "vartheta",
        "iota",
        "kappa",
        "lambda",
        "mu",
        "nu",
        "xi",
        "pi",
        "rho",
        "sigma",
        "tau",
        "upsilon",
        "phi",
        "varphi",
        "chi",
        "psi",
        "omega",
    ],
    &[
        "Gamma", "Delta", "Theta", "Lambda", "Xi", "Pi", "Sigma", "Upsilon", "Phi", "Psi", "Omega",
    ],
];

const SIGNS: &[&[&str]] = &[
    &[
        "pm", "mp", "times", "div", "cdot", "ast", "circ", "oplus", "otimes", "infty", "partial",
        "nabla", "ell", "hbar", "degree", "prime",
    ],
    &[
        "ne", "approx", "equiv", "sim", "cong", "propto", "le", "ge", "ll", "gg", "perp",
        "parallel",
    ],
    &[
        "in",
        "notin",
        "subset",
        "subseteq",
        "cup",
        "cap",
        "emptyset",
        "setminus",
        "forall",
        "exists",
        "neg",
        "wedge",
        "vee",
        "therefore",
    ],
    &[
        "to",
        "leftarrow",
        "leftrightarrow",
        "mapsto",
        "Rightarrow",
        "Leftarrow",
        "Leftrightarrow",
        "uparrow",
        "downarrow",
        "ldots",
        "cdots",
        "vdots",
        "ddots",
    ],
];

/// The character that LaTeX calls by this name.
pub fn sign(name: &str) -> Option<char> {
    craft_math::math_symbols::symbol(name)
}

pub fn groups() -> Vec<Group> {
    let group = |name, face, items| Group {
        name,
        face,
        items: Items::Structures(items),
    };
    vec![
        group(
            crate::t!("Fractions"),
            "\\frac{a}{b}",
            vec![
                of(crate::t!("Fraction"), "\\frac{⬚}{⬚}", "(⬚)/(⬚)"),
                of(crate::t!("Binomial Coefficient"), "\\binom{⬚}{⬚}", "(⬚¦⬚)"),
                of(crate::t!("Derivative"), "\\frac{d⬚}{dx}", "(d⬚)/dx"),
                of(
                    crate::t!("Partial Derivative"),
                    "\\frac{\\partial ⬚}{\\partial x}",
                    "(∂⬚)/(∂x)",
                ),
            ],
        ),
        group(
            crate::t!("Powers and Subscripts"),
            "x^2",
            vec![
                of(crate::t!("Power"), "⬚^{⬚}", "⬚^(⬚)"),
                of(crate::t!("Subscript"), "⬚_{⬚}", "⬚_(⬚)"),
                of(crate::t!("Subscript and Power"), "⬚_{⬚}^{⬚}", "⬚_(⬚)^(⬚)"),
                of(
                    crate::t!("Scripts on the Left"),
                    "{}_{⬚}^{⬚}⬚",
                    "_(⬚)^(⬚)▒⬚",
                ),
            ],
        ),
        group(
            crate::t!("Roots"),
            "\\sqrt{x}",
            vec![
                of(crate::t!("Square Root"), "\\sqrt{⬚}", "√(⬚)"),
                of(crate::t!("Cube Root"), "\\sqrt[3]{⬚}", "√(3&⬚)"),
                of(crate::t!("Root of Any Degree"), "\\sqrt[⬚]{⬚}", "√(⬚&⬚)"),
            ],
        ),
        group(
            crate::t!("Sums and Limits"),
            "\\sum{}",
            vec![
                of(crate::t!("Summation"), "\\sum_{⬚}^{⬚}{⬚}", "∑_(⬚)^(⬚)▒(⬚)"),
                of(
                    crate::t!("Sum with Lower Limit"),
                    "\\sum_{⬚}{⬚}",
                    "∑_(⬚)▒(⬚)",
                ),
                of(crate::t!("Product"), "\\prod_{⬚}^{⬚}{⬚}", "∏_(⬚)^(⬚)▒(⬚)"),
                of(crate::t!("Union"), "\\bigcup_{⬚}^{⬚}{⬚}", "⋃_(⬚)^(⬚)▒(⬚)"),
                of(
                    crate::t!("Intersection"),
                    "\\bigcap_{⬚}^{⬚}{⬚}",
                    "⋂_(⬚)^(⬚)▒(⬚)",
                ),
                of(crate::t!("Limit"), "\\lim_{⬚}{⬚}", "lim┬(⬚)\u{2061}(⬚)"),
            ],
        ),
        group(
            crate::t!("Integrals"),
            "\\int{}",
            vec![
                of(crate::t!("Integral"), "\\int{⬚}", "∫▒(⬚)"),
                of(
                    crate::t!("Integral with Limits"),
                    "\\int_{⬚}^{⬚}{⬚}",
                    "∫_(⬚)^(⬚)▒(⬚)",
                ),
                of(crate::t!("Double Integral"), "\\iint_{⬚}{⬚}", "∬_(⬚)▒(⬚)"),
                of(crate::t!("Triple Integral"), "\\iiint_{⬚}{⬚}", "∭_(⬚)▒(⬚)"),
                of(crate::t!("Contour Integral"), "\\oint_{⬚}{⬚}", "∮_(⬚)▒(⬚)"),
            ],
        ),
        group(
            crate::t!("Brackets"),
            "(x)",
            vec![
                of(crate::t!("Parentheses"), "\\left(⬚\\right)", "(⬚)"),
                of(crate::t!("Square Brackets"), "\\left[⬚\\right]", "[⬚]"),
                of(crate::t!("Braces"), "\\left\\{⬚\\right\\}", "{⬚}"),
                of(crate::t!("Absolute Value"), "\\left|⬚\\right|", "├|⬚|┤"),
                of(crate::t!("Norm"), "\\left\\|⬚\\right\\|", "‖⬚‖"),
                of(
                    crate::t!("Angle Brackets"),
                    "\\left\\langle ⬚\\right\\rangle",
                    "⟨⬚⟩",
                ),
                of(
                    crate::t!("Round Down"),
                    "\\left\\lfloor ⬚\\right\\rfloor",
                    "⌊⬚⌋",
                ),
                of(
                    crate::t!("Round Up"),
                    "\\left\\lceil ⬚\\right\\rceil",
                    "⌈⬚⌉",
                ),
            ],
        ),
        group(
            crate::t!("Functions"),
            "\\sin{}",
            vec![
                of(crate::t!("Sine"), "\\sin{⬚}", "sin\u{2061}(⬚)"),
                of(crate::t!("Cosine"), "\\cos{⬚}", "cos\u{2061}(⬚)"),
                of(crate::t!("Tangent"), "\\tan{⬚}", "tan\u{2061}(⬚)"),
                of(crate::t!("Natural Logarithm"), "\\ln{⬚}", "ln\u{2061}(⬚)"),
                of(
                    crate::t!("Logarithm with Base"),
                    "\\log_{⬚}{⬚}",
                    "log_(⬚)\u{2061}(⬚)",
                ),
                of(crate::t!("Exponential"), "\\exp{⬚}", "exp\u{2061}(⬚)"),
                of(crate::t!("Maximum"), "\\max_{⬚}{⬚}", "max┬(⬚)\u{2061}(⬚)"),
                of(crate::t!("Minimum"), "\\min_{⬚}{⬚}", "min┬(⬚)\u{2061}(⬚)"),
            ],
        ),
        group(
            crate::t!("Accents"),
            "\\vec{x}",
            vec![
                of(crate::t!("Vector"), "\\vec{⬚}", "⬚\u{20D7}"),
                of(crate::t!("Hat"), "\\hat{⬚}", "⬚\u{302}"),
                of(crate::t!("Tilde"), "\\tilde{⬚}", "⬚\u{303}"),
                of(crate::t!("Dot"), "\\dot{⬚}", "⬚\u{307}"),
                of(crate::t!("Two Dots"), "\\ddot{⬚}", "⬚\u{308}"),
                of(crate::t!("Line Above"), "\\overline{⬚}", "¯(⬚)"),
                of(crate::t!("Line Below"), "\\underline{⬚}", "▁(⬚)"),
                of(crate::t!("Brace Above"), "\\overbrace{⬚}^{⬚}", "⏞(⬚)┴(⬚)"),
                of(crate::t!("Brace Below"), "\\underbrace{⬚}_{⬚}", "⏟(⬚)┬(⬚)"),
            ],
        ),
        group(
            crate::t!("Matrices and Systems"),
            "\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}",
            vec![
                of(
                    crate::t!("Matrix in Parentheses"),
                    "\\begin{pmatrix}⬚ & ⬚ \\\\ ⬚ & ⬚\\end{pmatrix}",
                    "(■(⬚&⬚@⬚&⬚))",
                ),
                of(
                    crate::t!("Matrix in Square Brackets"),
                    "\\begin{bmatrix}⬚ & ⬚ \\\\ ⬚ & ⬚\\end{bmatrix}",
                    "[■(⬚&⬚@⬚&⬚)]",
                ),
                of(
                    crate::t!("Determinant"),
                    "\\begin{vmatrix}⬚ & ⬚ \\\\ ⬚ & ⬚\\end{vmatrix}",
                    "├|■(⬚&⬚@⬚&⬚)|┤",
                ),
                of(
                    crate::t!("Three by Three Matrix"),
                    "\\begin{pmatrix}⬚ & ⬚ & ⬚ \\\\ ⬚ & ⬚ & ⬚ \\\\ ⬚ & ⬚ & ⬚\\end{pmatrix}",
                    "(■(⬚&⬚&⬚@⬚&⬚&⬚@⬚&⬚&⬚))",
                ),
                of(
                    crate::t!("Column Vector"),
                    "\\begin{pmatrix}⬚ \\\\ ⬚ \\\\ ⬚\\end{pmatrix}",
                    "(■(⬚@⬚@⬚))",
                ),
                of(
                    crate::t!("Cases"),
                    "\\begin{cases}⬚ & ⬚ \\\\ ⬚ & ⬚\\end{cases}",
                    "{█(⬚&⬚@⬚&⬚)┤",
                ),
                of(
                    crate::t!("Aligned Equations"),
                    "\\begin{aligned}⬚ & =⬚ \\\\ ⬚ & =⬚\\end{aligned}",
                    "█(⬚&=⬚@⬚&=⬚)",
                ),
            ],
        ),
        Group {
            name: crate::t!("Greek Letters"),
            face: "\\alpha",
            items: Items::Signs(GREEK),
        },
        Group {
            name: crate::t!("Signs"),
            face: "\\pm",
            items: Items::Signs(SIGNS),
        },
    ]
}
