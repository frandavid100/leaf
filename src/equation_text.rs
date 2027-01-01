//! Equations as text: LaTeX and UnicodeMath, Word's own notation, to and from the tree that an
//! equation is.
//!
//! An equation of a file is offered as text only if reading that text gives the same equation
//! back ([`write`]). What text can't say, such as the size of the letters or how a bracket
//! grows, doesn't count as a difference: [`weave`] takes it from the original for everything
//! that the person leaves as it was.
use craft_math::{
    MNode, MRun,
    math::{Arg, ColJc, FracKind, LimLoc, MScr, MSty, ScriptKind},
    math::{is_integral, is_nary_char, math_alnum, math_class, parse_linear, to_linear},
    math_latex::parse_latex_checked,
    math_linear::{FUNCTION_NAMES, PLACEHOLDER},
    math_symbols::{name_of, symbol},
    math_tree::{child, child_count, child_mut, each_run_mut},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Notation {
    #[default]
    UnicodeMath,
    Latex,
}

pub const MAX_LENGTH: usize = 8192;

/// Why a text is not an equation yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Empty,
    TooLong,
    Unfinished,
    /// A slot of a structure still has its dotted box.
    EmptyBox,
    /// A command or environment that equations can't hold.
    Unknown(String),
}

/// The equation that a text says.
pub fn read(text: &str, notation: Notation) -> Result<Arg, Problem> {
    if text.trim().is_empty() {
        return Err(Problem::Empty);
    }
    if text.len() > MAX_LENGTH {
        return Err(Problem::TooLong);
    }
    let nodes = match notation {
        Notation::UnicodeMath => {
            if !brackets_match(text) || text.trim_end().ends_with(['^', '_', '/']) {
                return Err(Problem::Unfinished);
            }
            parse_linear(text)
        }
        Notation::Latex => read_latex(text)?,
    };
    if nodes.is_empty() {
        return Err(Problem::Empty);
    }
    Ok(nodes)
}

/// An equation as text that reads back as the same equation, if there is one.
pub fn write(nodes: &Arg, notation: Notation) -> Option<String> {
    texts(nodes, notation).find(|text| read(text, notation).is_ok_and(|read| same(&read, nodes)))
}

/// What is being written, in the other notation. Here `(x)` can become a bracket that grows with
/// what it holds or stop being one: one notation always makes them, and the other never does.
pub fn convert(text: &str, from: Notation, to: Notation) -> Option<String> {
    let nodes = read(text, from).ok()?;
    let plain = loosen(&nodes);
    write(&nodes, to).or_else(|| {
        texts(&nodes, to).find(|text| read(text, to).is_ok_and(|read| same(&loosen(&read), &plain)))
    })
}

fn texts(nodes: &Arg, notation: Notation) -> Box<dyn Iterator<Item = String> + '_> {
    match notation {
        Notation::UnicodeMath => Box::new(
            [false, true]
                .into_iter()
                .map(|apart| to_linear(&for_unicode(nodes, apart))),
        ),
        Notation::Latex => Box::new(
            [true, false]
                .into_iter()
                .filter_map(|tidy| Writer::new(tidy).equation(nodes)),
        ),
    }
}

/// UnicodeMath has a character for each letter in bold or in another alphabet. `apart` ends
/// fractions and scripts with a space, so that `½x` isn't read as `1/(2x)`.
fn for_unicode(nodes: &Arg, apart: bool) -> Arg {
    let mut out = Arg::new();
    for (i, node) in nodes.iter().enumerate() {
        let mut node = node.clone();
        if let MNode::Run(run) = &mut node {
            let (nor, sty, scr) = style(run);
            if !nor && (scr != MScr::Roman || matches!(sty, Some(MSty::Bold | MSty::BoldItalic))) {
                run.text = drawn(run);
                (run.sty, run.scr) = (None, MScr::Roman);
            }
        }
        for i in 0..child_count(&node) {
            if let Some(child) = child_mut(&mut node, i) {
                *child = for_unicode(child, apart);
            }
        }
        // A function's brackets are taken as UnicodeMath's own: the ones to draw go inside.
        if apart
            && let MNode::Func { e, .. } = &mut node
            && let [MNode::Delim { beg: Some('('), .. }] = e.as_slice()
        {
            let inside = std::mem::take(e);
            e.push(MNode::Delim {
                beg: Some('('),
                end: Some(')'),
                sep: None,
                grow: true,
                shp_match: false,
                elems: vec![inside],
            });
        }
        let built = !matches!(node, MNode::Run(_) | MNode::Delim { .. });
        out.push(node);
        if apart && built && i + 1 < nodes.len() {
            out.push(MNode::Run(MRun::new(" ")));
        }
    }
    out
}

/// Brackets and functions as the characters they start with.
fn loosen(nodes: &Arg) -> Arg {
    let mut out = Arg::new();
    for node in nodes {
        match node {
            MNode::Delim {
                beg,
                end,
                sep,
                elems,
                ..
            } => {
                let bracket = |c: &Option<char>| c.map(|c| MNode::Run(MRun::new(c)));
                out.extend(bracket(beg));
                for (i, elem) in elems.iter().enumerate() {
                    if i > 0 {
                        out.extend(bracket(sep));
                    }
                    out.extend(loosen(elem));
                }
                out.extend(bracket(end));
            }
            MNode::Func { name, e } => {
                out.extend(loosen(name));
                out.extend(loosen(e));
            }
            node => {
                let mut node = node.clone();
                for i in 0..child_count(&node) {
                    if let Some(child) = child_mut(&mut node, i) {
                        *child = loosen(child);
                    }
                }
                out.push(node);
            }
        }
    }
    out
}

/// Every bracket is closed, by one of any kind: `[0,1)` is fine. UnicodeMath's `├` and `┤` are
/// for the brackets that have no partner.
fn brackets_match(text: &str) -> bool {
    let mut depth = 0_i32;
    for c in text.chars() {
        match c {
            '├' | '┤' => return true,
            '(' | '[' | '{' | '〖' => depth += 1,
            ')' | ']' | '}' | '〗' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
    }
    depth == 0
}

// ---------------------------------------------------------------------------------- LaTeX, in

fn read_latex(text: &str) -> Result<Arg, Problem> {
    let text = without_delimiters(text);
    if text.is_empty() {
        return Err(Problem::Empty);
    }
    let prepared = prepare(text, 0).ok_or(Problem::Unfinished)?;
    let mut nodes = parse_latex_checked(&prepared).map_err(|lost| {
        // A sentence in English that names it: "The link \href".
        let name = lost.split(' ').next_back().unwrap_or_default();
        Problem::Unknown(name.to_owned())
    })?;
    settle(&mut nodes);
    Ok(nodes)
}

/// What is around an equation in a LaTeX document: `$…$`, `\[…\]`, `\begin{equation}…`.
fn without_delimiters(text: &str) -> &str {
    const AROUND: [(&str, &str); 9] = [
        ("$$", "$$"),
        ("$", "$"),
        ("\\[", "\\]"),
        ("\\(", "\\)"),
        ("\\begin{equation}", "\\end{equation}"),
        ("\\begin{equation*}", "\\end{equation*}"),
        ("\\begin{displaymath}", "\\end{displaymath}"),
        ("\\begin{math}", "\\end{math}"),
        ("\\displaystyle", ""),
    ];
    let mut text = text.trim();
    while let Some(inside) = AROUND.iter().find_map(|(start, end)| {
        let inside = text.strip_prefix(start)?.strip_suffix(end)?;
        (!inside.trim().is_empty()).then_some(inside.trim())
    }) {
        text = inside;
    }
    text
}

const TEXT_COMMANDS: [&str; 9] = [
    "text",
    "textrm",
    "mbox",
    "hbox",
    "textnormal",
    "textbf",
    "textit",
    "emph",
    "textsf",
];

/// What `\not` is put before. The longest first: `\in` starts `\infty`, but nobody negates it.
const NEGATED: [(&str, &str); 11] = [
    ("=", "ne"),
    ("<", "nless"),
    (">", "ngtr"),
    ("\\subseteq", "nsubseteq"),
    ("\\subset", "nsubset"),
    ("\\equiv", "nequiv"),
    ("\\exists", "nexists"),
    ("\\approx", "napprox"),
    ("\\sim", "nsim"),
    ("\\mid", "nmid"),
    ("\\in", "notin"),
];

/// Commands with an argument that are also the name of a character.
const STRUCTURES: [&str; 20] = [
    "sqrt",
    "hat",
    "check",
    "tilde",
    "acute",
    "grave",
    "dot",
    "ddot",
    "dddot",
    "breve",
    "bar",
    "vec",
    "overbrace",
    "underbrace",
    "overparen",
    "underparen",
    "overbracket",
    "underbracket",
    "overline",
    "underline",
];

/// What a group opened now would be.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    Plain,
    /// The argument of a command.
    Argument,
    /// What a sum, an integral and the like apply to.
    Operand,
    /// What a function applies to.
    Variable,
    /// A script, which leaves things as they were before it.
    Script(Before),
}

#[derive(Clone, Copy, PartialEq)]
enum Before {
    Anything,
    Operand,
    Variable,
}

impl Next {
    fn script(self) -> Self {
        Self::Script(match self {
            Self::Operand => Before::Operand,
            Self::Variable => Before::Variable,
            _ => Before::Anything,
        })
    }

    /// What comes after a letter or a group.
    fn then(self) -> Self {
        match self {
            Self::Script(Before::Operand) => Self::Operand,
            Self::Script(Before::Variable) => Self::Variable,
            _ => Self::Plain,
        }
    }
}

/// Brackets inside brackets past this are left as the characters they are.
const MAX_BRACKETS: usize = 24;

struct Group {
    close: char,
    /// Where it starts in the text written, when it has to be kept together.
    start: Option<usize>,
    was: Next,
}

/// LaTeX as the reader takes it. The reader forgets that `{ab}` is one thing, so `{ab}_i` would
/// put the index on the `b` alone: such groups get a bracket that isn't drawn, which [`settle`]
/// takes off again. `None` if something is missing its end.
fn prepare(text: &str, depth: usize) -> Option<String> {
    let mut out = String::with_capacity(text.len() + 32);
    let mut groups: Vec<Group> = Vec::new();
    let mut fences = 0_i32;
    let mut environments: Vec<String> = Vec::new();
    let mut next = Next::Plain;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        match c {
            '%' => {
                rest = after
                    .split_once('\n')
                    .map_or("", |(_, next_line)| next_line);
                continue;
            }
            '\\' => {
                let letters = after.len()
                    - after
                        .trim_start_matches(|c: char| c.is_ascii_alphabetic())
                        .len();
                if letters == 0 {
                    let symbol = after.chars().next()?;
                    out.push('\\');
                    out.push(symbol);
                    rest = &after[symbol.len_utf8()..];
                    next = Next::Plain;
                    continue;
                }
                let (name, tail) = after.split_at(letters);
                let braces = || {
                    let inside = tail.trim_start().strip_prefix('{')?;
                    let end = closing(inside)?;
                    Some((&inside[..end], &inside[end + 1..]))
                };
                match name {
                    "label" => {
                        rest = braces()?.1;
                        continue;
                    }
                    "nonumber" | "notag" => {
                        rest = tail;
                        continue;
                    }
                    // Already there in `\lim`, and the reader knows them in operators only.
                    "limits" | "nolimits" if next != Next::Operand => {
                        rest = tail;
                        continue;
                    }
                    // Said with what the reader knows.
                    "pmod" | "substack" | "xrightarrow" | "xleftarrow" => {
                        let (inside, tail) = braces()?;
                        let inside = prepare(inside, depth + 1).filter(|_| depth < MAX_BRACKETS)?;
                        out.push_str(&match name {
                            "pmod" => format!("\\quad(\\mathrm{{mod}}\\ {inside})"),
                            "substack" => format!("\\begin{{matrix}}{inside}\\end{{matrix}}"),
                            "xrightarrow" => format!("\\overset{{{inside}}}{{\\longrightarrow}}"),
                            _ => format!("\\overset{{{inside}}}{{\\longleftarrow}}"),
                        });
                        rest = tail;
                        next = Next::Plain;
                        continue;
                    }
                    "not" => {
                        let (without, tail) = NEGATED
                            .iter()
                            .find_map(|(yes, no)| Some((no, tail.trim_start().strip_prefix(yes)?)))
                            .unwrap_or((&"not", tail));
                        out.push_str(&format!("\\{without} "));
                        rest = tail;
                        next = Next::Plain;
                        continue;
                    }
                    "begin" | "end" => {
                        let (environment, tail) = braces()?;
                        if name == "begin" {
                            environments.push(environment.to_owned());
                        } else if environments.pop().as_deref() != Some(environment) {
                            return None;
                        }
                        out.push_str(&format!("\\{name}{{{environment}}}"));
                        rest = tail;
                        // Only these take anything else.
                        let columns = name == "begin" && environment.starts_with("array");
                        next = if columns { Next::Argument } else { Next::Plain };
                        continue;
                    }
                    "left" => fences += 1,
                    "right" => {
                        fences -= 1;
                        if fences < 0 {
                            return None;
                        }
                    }
                    _ if TEXT_COMMANDS.contains(&name) => {
                        // Spaces, and everything else, are part of the text.
                        if let Some((words, tail)) = braces() {
                            out.push_str(&format!("\\{name}{{{words}}}"));
                            rest = tail;
                            next = Next::Plain;
                            continue;
                        }
                    }
                    _ => {}
                }
                out.push('\\');
                out.push_str(name);
                rest = tail;
                next = match name {
                    _ if STRUCTURES.contains(&name) => Next::Argument,
                    _ if FUNCTION_NAMES.contains(&name) => Next::Variable,
                    "operatorname" => {
                        // The name, and then it is like any other function.
                        let star = rest.trim_start().starts_with('*');
                        let named = rest.trim_start().trim_start_matches('*').trim_start();
                        let inside = named.strip_prefix('{')?;
                        let end = closing(inside)?;
                        let star = if star { "*" } else { "" };
                        out.push_str(&format!("{star}{{{}}}", &inside[..end]));
                        rest = &inside[end + 1..];
                        Next::Variable
                    }
                    "limits" | "nolimits" => next,
                    _ => match symbol(name) {
                        Some(c) if is_nary_char(c) => Next::Operand,
                        Some(_) => Next::Plain,
                        None => Next::Argument,
                    },
                };
                if matches!(name, "left" | "right" | "middle") {
                    // The bracket itself is no group, whatever it is.
                    let space = rest.len() - rest.trim_start().len();
                    rest = &rest[space..];
                    let bracket = rest.chars().next()?;
                    if bracket != '\\' {
                        out.push(bracket);
                        rest = &rest[bracket.len_utf8()..];
                    }
                    next = Next::Plain;
                }
                continue;
            }
            '{' => {
                let end = closing(after)?;
                let then = after[end + 1..].trim_start();
                let together = match next {
                    Next::Plain => then.starts_with(['^', '_']),
                    Next::Operand => true,
                    _ => false,
                };
                groups.push(Group {
                    close: '}',
                    start: together.then_some(out.len()),
                    was: next,
                });
                out.push('{');
                next = Next::Plain;
            }
            '[' if next == Next::Argument => {
                groups.push(Group {
                    close: ']',
                    start: None,
                    was: next,
                });
                out.push('[');
                next = Next::Plain;
            }
            '}' | ']' if groups.last().is_some_and(|g| g.close == c) => {
                let group = groups.pop()?;
                out.push(c);
                if let Some(start) = group.start {
                    out.insert_str(start, "\\left.");
                    out.push_str("\\right.");
                }
                next = match group.was {
                    Next::Argument => Next::Argument,
                    was => was.then(),
                };
            }
            '}' | '$' => return None,
            '^' | '_' => {
                out.push(c);
                next = next.script();
            }
            c if c.is_whitespace() => out.push(' '),
            // `f'` is how everybody writes a prime.
            '\'' => {
                out.push('′');
                next = Next::Plain;
            }
            // Typed or pasted as it is: an operator like the one with a name.
            c if is_nary_char(c) && name_of(c).is_some() => {
                out.push_str(&format!("\\{} ", name_of(c)?));
                next = Next::Operand;
            }
            // `\sin(x)` and `(x+1)^2`: the bracket is one thing, and not its first or last letter.
            '(' | '[' if depth < MAX_BRACKETS => {
                let whole = partner(after, c).and_then(|end| {
                    let tail = &after[end + 1..];
                    (next == Next::Variable || tail.trim_start().starts_with(['^', '_']))
                        .then(|| Some((prepare(&after[..end], depth + 1)?, tail)))?
                });
                if let Some((inside, tail)) = whole {
                    let close = if c == '(' { ')' } else { ']' };
                    out.push_str(&format!("\\left{c}{inside}\\right{close}"));
                    rest = tail;
                    next = next.then();
                    continue;
                }
                out.push(c);
                next = next.then();
            }
            '*' if next == Next::Argument => out.push(c),
            c => {
                out.push(c);
                next = next.then();
            }
        }
        rest = after;
    }
    let complete = groups.iter().all(|g| g.close == ']')
        && fences == 0
        && environments.is_empty()
        && !matches!(next, Next::Script(_));
    complete.then_some(out)
}

/// Where the group that `text` is inside of ends.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut escaped = false;
    for (at, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' if depth == 0 => return Some(at),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Where the bracket that `text` is inside of ends, if that is in the same argument and cell.
fn partner(text: &str, open: char) -> Option<usize> {
    let close = if open == '(' { ')' } else { ']' };
    let mut depth = 0;
    let mut from = 0;
    while let Some(at) = text[from..].find(|c| c == open || c == close || "{}&\\".contains(c)) {
        let at = from + at;
        let c = text[at..].chars().next()?;
        from = at + 1;
        match c {
            '{' => from += closing(&text[from..])? + 1,
            '}' | '&' => return None,
            '\\' => {
                let next = text[from..].chars().next()?;
                let word = ["left", "right", "middle", "begin", "end"];
                if next == '\\' || word.iter().any(|w| text[from..].starts_with(w)) {
                    return None;
                }
                from += next.len_utf8();
            }
            c if c == open => depth += 1,
            _ if depth == 0 => return Some(at),
            _ => depth -= 1,
        }
    }
    None
}

/// What a bracket that isn't drawn holds, if the node is one.
fn undrawn(node: &MNode) -> Option<&Arg> {
    match node {
        MNode::Delim {
            beg: None,
            end: None,
            elems,
            ..
        } if elems.len() == 1 => elems.first(),
        _ => None,
    }
}

/// Undo what [`prepare`] did for the reader.
fn settle(nodes: &mut Arg) {
    let mut settled: Arg = Vec::with_capacity(nodes.len());
    for mut node in std::mem::take(nodes) {
        let mut beside = Vec::new();
        match &mut node {
            MNode::Script { base, .. } => {
                if let [only] = base.as_slice()
                    && let Some(inside) = undrawn(only).cloned()
                {
                    *base = inside;
                }
            }
            // The operand was marked: what the reader took after it isn't part of it.
            MNode::Nary { e, .. } => {
                if let Some(inside) = e.first().and_then(undrawn).cloned() {
                    beside = e.split_off(1);
                    *e = inside;
                }
            }
            _ => {}
        }
        for i in 0..child_count(&node) {
            if let Some(child) = child_mut(&mut node, i) {
                settle(child);
            }
        }
        // `{}_6^{14}C`: scripts before a letter.
        let before = match settled.last() {
            Some(MNode::Script {
                kind: ScriptKind::SubSup,
                base,
                sub,
                sup,
            }) if base.is_empty() => Some((sub.clone(), sup.clone())),
            _ => None,
        };
        if let Some((sub, sup)) = before {
            settled.pop();
            let pre = |base| MNode::Script {
                kind: ScriptKind::Pre,
                base,
                sub,
                sup,
            };
            if let MNode::Run(run) = &mut node
                && let Some(first) = run.text.chars().next()
            {
                let base = MRun {
                    text: first.to_string(),
                    ..run.clone()
                };
                run.text.remove(0);
                settled.push(pre(vec![MNode::Run(base)]));
                if run.text.is_empty() {
                    continue;
                }
            } else {
                settled.push(pre(vec![node]));
                settle(&mut beside);
                settled.extend(beside);
                continue;
            }
        }
        settled.push(node);
        settle(&mut beside);
        settled.extend(beside);
    }
    *nodes = gather(settled);
}

/// Join the runs that only differ in their text. `\tag` writes `# (1)`, and Word `#(1)`.
fn gather(mut nodes: Arg) -> Arg {
    for node in &mut nodes {
        if let MNode::Run(run) = node
            && !run.lit
            && !run.nor
            && let Some(at) = run.text.find("# (")
        {
            run.text.remove(at + 1);
        }
    }
    let mut out: Arg = Vec::with_capacity(nodes.len());
    for node in nodes {
        if let MNode::Run(run) = &node
            && let Some(MNode::Run(last)) = out.last_mut()
            && run.brk.is_none()
        {
            let like_last = MRun {
                text: last.text.clone(),
                brk: last.brk,
                ..run.clone()
            };
            if like_last == *last {
                last.text.push_str(&run.text);
                continue;
            }
        }
        out.push(node);
    }
    out
}

// --------------------------------------------------------------------------------- LaTeX, out

/// Writes LaTeX as a person would. Nothing here has to be perfect: [`write`] reads the result
/// and drops what doesn't give the same equation.
struct Writer {
    out: String,
    /// Leave out the braces that are not needed.
    tidy: bool,
    fits: bool,
    /// The end of a script without braces, which a letter after it would hide.
    script_end: usize,
}

impl Writer {
    fn new(tidy: bool) -> Self {
        Self {
            out: String::new(),
            tidy,
            fits: true,
            script_end: 0,
        }
    }

    fn equation(mut self, nodes: &Arg) -> Option<String> {
        self.arg(nodes);
        self.fits.then(|| self.out.trim_end().to_owned())
    }

    fn push(&mut self, text: &str) {
        let word = self.out.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let command =
            word.len() < self.out.len() && word.ends_with('\\') && !word.ends_with("\\\\");
        let after_script = self.script_end > 0 && self.script_end == self.out.len();
        if command && text.starts_with(|c: char| c.is_ascii_alphabetic())
            || after_script && text.starts_with(|c: char| c.is_ascii_alphanumeric())
        {
            self.out.push(' ');
        }
        self.out.push_str(text);
    }

    fn braced(&mut self, nodes: &Arg) {
        self.out.push('{');
        self.arg(nodes);
        self.out.push('}');
    }

    /// An argument: a single letter or digit needs no braces.
    fn script(&mut self, mark: char, nodes: &Arg) {
        self.out.push(mark);
        match nodes.as_slice() {
            [MNode::Run(run)]
                if self.tidy
                    && style(run) == (false, None, MScr::Roman)
                    && run.text.len() == 1
                    && run.text.chars().all(|c| c.is_ascii_alphanumeric()) =>
            {
                self.out.push_str(&run.text);
                self.script_end = self.out.len();
            }
            _ => self.braced(nodes),
        }
    }

    fn arg(&mut self, nodes: &Arg) {
        for (i, node) in nodes.iter().enumerate() {
            self.node(node, nodes.get(i + 1));
        }
    }

    fn command(&mut self, name: &str, arguments: &[&Arg]) {
        self.push("\\");
        self.out.push_str(name);
        for argument in arguments {
            self.braced(argument);
        }
    }

    fn node(&mut self, node: &MNode, next: Option<&MNode>) {
        match node {
            MNode::Run(run) => self.run(run),
            MNode::Frac { kind, num, den } => match kind {
                FracKind::Bar => self.command("frac", &[num, den]),
                FracKind::NoBar => self.command("genfrac{}{}{0pt}{}", &[num, den]),
                FracKind::Linear | FracKind::Skewed => self.fits = false,
            },
            MNode::Script {
                kind,
                base,
                sub,
                sup,
            } => {
                if *kind == ScriptKind::Pre {
                    self.push("{}");
                    self.script('_', sub);
                    self.script('^', sup);
                    match base.as_slice() {
                        [MNode::Run(run)] if run.text.chars().count() != 1 => self.fits = false,
                        [_] => self.arg(base),
                        _ => self.fits = false,
                    }
                    return;
                }
                self.base(base);
                if *kind != ScriptKind::Sup {
                    self.script('_', sub);
                }
                if *kind != ScriptKind::Sub {
                    self.script('^', sup);
                }
            }
            MNode::Rad { deg, deg_hide, e } => {
                self.push("\\sqrt");
                if !deg_hide && !deg.is_empty() {
                    self.out.push('[');
                    self.braced_if(deg, |text| text.contains(']'));
                    self.out.push(']');
                }
                self.braced(e);
            }
            MNode::Nary {
                chr,
                lim_loc,
                sub_hide,
                sup_hide,
                sub,
                sup,
                e,
                ..
            } => {
                let Some(name) = name_of(*chr) else {
                    self.fits = false;
                    return;
                };
                self.command(name, &[]);
                match limits(*chr, *lim_loc) {
                    LimLoc::UndOvr if is_integral(*chr) => self.out.push_str("\\limits"),
                    LimLoc::SubSup if !is_integral(*chr) => self.out.push_str("\\nolimits"),
                    _ => {}
                }
                if !sub_hide && !sub.is_empty() {
                    self.script('_', sub);
                }
                if !sup_hide && !sup.is_empty() {
                    self.script('^', sup);
                }
                if e.is_empty() {
                    if next.is_some_and(|next| !ends_operand(next)) {
                        self.out.push_str("{}");
                    }
                } else if self.tidy && !e.iter().any(ends_operand) && next.is_none_or(ends_operand)
                {
                    self.operand(e);
                } else {
                    self.braced(e);
                }
            }
            MNode::Delim {
                beg,
                end,
                sep,
                elems,
                ..
            } => self.delimiters(*beg, *end, *sep, elems),
            MNode::Func { name, e } => self.function(name, e),
            MNode::Lim { upper, e, lim } => match e.as_slice() {
                [MNode::GroupChr { top, .. }] if top == upper => {
                    self.arg(e);
                    self.script(if *upper { '^' } else { '_' }, lim);
                }
                _ => self.command(if *upper { "overset" } else { "underset" }, &[lim, e]),
            },
            MNode::Acc { chr, e } => {
                let name = match chr {
                    '\u{302}' | '^' => "hat",
                    '\u{303}' | '~' => "tilde",
                    '\u{307}' => "dot",
                    '\u{308}' => "ddot",
                    '\u{20DB}' => "dddot",
                    '\u{30C}' => "check",
                    '\u{306}' => "breve",
                    '\u{301}' => "acute",
                    '\u{300}' => "grave",
                    '\u{305}' => "bar",
                    '\u{20D6}' => "overleftarrow",
                    '\u{20E1}' => "overleftrightarrow",
                    '\u{30A}' => "mathring",
                    '\u{20D7}' if units(e).len() > 1 => "overrightarrow",
                    '\u{20D7}' => "vec",
                    _ => {
                        self.fits = false;
                        return;
                    }
                };
                self.command(name, &[e]);
            }
            MNode::Bar { top, e } => {
                self.command(if *top { "overline" } else { "underline" }, &[e]);
            }
            MNode::BorderBox { e, .. } => self.command("boxed", &[e]),
            MNode::GroupChr { chr, e, .. } => {
                let name = match chr {
                    '⏞' => "overbrace",
                    '⏟' => "underbrace",
                    '⏜' => "overparen",
                    '⏝' => "underparen",
                    '⎴' => "overbracket",
                    '⎵' => "underbracket",
                    '←' => "underleftarrow",
                    '→' => "underrightarrow",
                    '↔' => "underleftrightarrow",
                    _ => {
                        self.fits = false;
                        return;
                    }
                };
                self.command(name, &[e]);
            }
            MNode::EqArr { rows } => match rows.as_slice() {
                [row] if numbered(row) => self.row(row),
                _ => self.rows("aligned", rows),
            },
            MNode::Matrix { rows, col_jc } => self.matrix("", rows, col_jc),
            MNode::Phant { e, .. } => self.command("phantom", &[e]),
            // A box only changes where a line may break, and LaTeX has nothing like it.
            MNode::Boxed { .. } => self.fits = false,
        }
    }

    /// After an operator or a function, apart from it if it isn't another command.
    fn operand(&mut self, e: &Arg) {
        let start = self.out.len();
        if let [MNode::Delim { .. }] = e.as_slice() {
            self.base(e);
        } else {
            self.arg(e);
        }
        if !self.out[start..].starts_with(['\\', '(', '[', ' ']) {
            self.out.insert(start, ' ');
        }
    }

    fn braced_if(&mut self, nodes: &Arg, needed: impl Fn(&str) -> bool) {
        let start = self.out.len();
        self.arg(nodes);
        if needed(&self.out[start..]) {
            self.out.insert(start, '{');
            self.out.push('}');
        }
    }

    /// What scripts are put on.
    fn base(&mut self, base: &Arg) {
        let alone = match base.as_slice() {
            [MNode::Run(run)] => {
                let letters = run.text.chars().count();
                // By itself a closing bracket would take the whole bracket with it.
                (letters == 1 && !matches!(run.text.as_str(), ")" | "]"))
                    || (letters > 0 && style(run) != (false, None, MScr::Roman) && run.nor)
            }
            [
                MNode::Script { .. }
                | MNode::Nary { .. }
                | MNode::Func { .. }
                | MNode::GroupChr { .. }
                | MNode::Lim { .. }
                | MNode::EqArr { .. },
            ] => false,
            [_] => true,
            _ => false,
        };
        if let [
            MNode::Delim {
                beg: Some(open @ ('(' | '[')),
                end: Some(close @ (')' | ']')),
                elems,
                ..
            },
        ] = base.as_slice()
            && self.tidy
            && (*open == '(') == (*close == ')')
            && let [inside] = elems.as_slice()
            && !matches!(
                inside.as_slice(),
                [MNode::Matrix { .. }
                    | MNode::Frac {
                        kind: FracKind::NoBar,
                        ..
                    }]
            )
        {
            self.out.push(*open);
            self.arg(inside);
            self.out.push(*close);
        } else if alone && self.tidy {
            self.arg(base);
        } else {
            self.braced(base);
        }
    }

    fn function(&mut self, name: &Arg, e: &Arg) {
        let named = |writer: &mut Self, name: &Arg, limits: bool| match name.as_slice() {
            [MNode::Run(run)] if !run.nor && style(run) == style(&MRun::plain(&*run.text)) => {
                if FUNCTION_NAMES.contains(&run.text.as_str()) {
                    writer.command(&run.text, &[]);
                } else {
                    writer.push(if limits {
                        "\\operatorname*{"
                    } else {
                        "\\operatorname{"
                    });
                    writer.words(&run.text);
                    writer.out.push('}');
                }
            }
            _ => writer.fits = false,
        };
        match name.as_slice() {
            [
                MNode::Script {
                    kind: kind @ (ScriptKind::Sub | ScriptKind::Sup),
                    base,
                    sub,
                    sup,
                },
            ] => {
                named(self, base, false);
                if *kind == ScriptKind::Sub {
                    self.script('_', sub);
                } else {
                    self.script('^', sup);
                }
            }
            [
                MNode::Lim {
                    upper: false,
                    e,
                    lim,
                },
            ] => {
                named(self, e, true);
                self.script('_', lim);
            }
            _ => named(self, name, false),
        }
        if self.tidy && units(e).len() == 1 {
            self.operand(e);
        } else {
            self.braced(e);
        }
    }

    fn delimiters(
        &mut self,
        beg: Option<char>,
        end: Option<char>,
        sep: Option<char>,
        elems: &[Arg],
    ) {
        if let [only] = elems
            && let [inside] = only.as_slice()
        {
            match (inside, beg, end) {
                (
                    MNode::Frac {
                        kind: FracKind::NoBar,
                        num,
                        den,
                    },
                    Some('('),
                    Some(')'),
                ) => return self.command("binom", &[num, den]),
                (MNode::EqArr { rows }, Some('{'), None) => return self.rows("cases", rows),
                (MNode::EqArr { rows }, None, Some('}')) => return self.rows("rcases", rows),
                (MNode::Matrix { rows, col_jc }, Some(beg), Some(end)) if centered(col_jc) => {
                    let kind = match (beg, end) {
                        ('(', ')') => "p",
                        ('[', ']') => "b",
                        ('{', '}') => "B",
                        ('|', '|') => "v",
                        ('‖', '‖') => "V",
                        _ => "",
                    };
                    if !kind.is_empty() {
                        return self.matrix(kind, rows, col_jc);
                    }
                }
                _ => {}
            }
        }
        self.push("\\left");
        self.bracket(beg);
        for (i, elem) in elems.iter().enumerate() {
            if i > 0 {
                self.push("\\middle");
                self.bracket(sep);
                self.fits &= sep.is_some();
            }
            self.arg(elem);
        }
        self.push("\\right");
        self.bracket(end);
    }

    fn bracket(&mut self, bracket: Option<char>) {
        match bracket {
            None => self.out.push('.'),
            Some(c @ ('{' | '}')) => self.out.extend(['\\', c]),
            Some('‖') => self.out.push_str("\\|"),
            Some(c) if c.is_ascii() => self.out.push(c),
            Some(c) => match name_of(c) {
                Some(name) => {
                    self.out.push('\\');
                    self.out.push_str(name);
                }
                None => self.out.push(c),
            },
        }
    }

    fn rows(&mut self, environment: &str, rows: &[Arg]) {
        self.push(&format!("\\begin{{{environment}}}"));
        for (i, row) in rows.iter().enumerate() {
            if i > 0 {
                self.out.push_str(" \\\\ ");
            }
            self.row(row);
        }
        self.out.push_str(&format!("\\end{{{environment}}}"));
    }

    /// A row of aligned equations, where `&` and `#` have a meaning.
    fn row(&mut self, row: &Arg) {
        for (i, node) in row.iter().enumerate() {
            let MNode::Run(run) = node else {
                self.node(node, row.get(i + 1));
                continue;
            };
            if run.lit || run.nor {
                self.run(run);
                continue;
            }
            let (text, number) = match run.text.split_once('#') {
                Some((text, number)) => (text, Some(number)),
                None => (run.text.as_str(), None),
            };
            for (i, part) in text.split('&').enumerate() {
                if i > 0 {
                    self.out.push_str(" & ");
                }
                self.run(&MRun {
                    text: part.to_owned(),
                    ..run.clone()
                });
            }
            if let Some(number) = number {
                self.push("\\tag*{");
                self.words(number);
                self.out.push('}');
            }
        }
    }

    fn matrix(&mut self, kind: &str, rows: &[Vec<Arg>], col_jc: &[ColJc]) {
        let environment = if centered(col_jc) {
            self.push(&format!("\\begin{{{kind}matrix}}"));
            format!("{kind}matrix")
        } else {
            let widest = rows
                .iter()
                .map(Vec::len)
                .max()
                .unwrap_or(0)
                .max(col_jc.len());
            let columns: String = (0..widest)
                .map(|i| match col_jc.get(i) {
                    Some(ColJc::Left) => 'l',
                    Some(ColJc::Right) => 'r',
                    _ => 'c',
                })
                .collect();
            self.push(&format!("\\begin{{array}}{{{columns}}}"));
            "array".to_owned()
        };
        for (i, row) in rows.iter().enumerate() {
            if i > 0 {
                self.out.push_str(" \\\\ ");
            }
            for (i, cell) in row.iter().enumerate() {
                if i > 0 {
                    self.out.push_str(" & ");
                }
                self.arg(cell);
            }
        }
        self.out.push_str(&format!("\\end{{{environment}}}"));
    }

    fn run(&mut self, run: &MRun) {
        if run.text.is_empty() {
            return;
        }
        let command = match style(run) {
            (false, None, MScr::Roman) => None,
            (true, None | Some(MSty::Plain), MScr::Roman) => Some("text"),
            (true, Some(MSty::Bold), MScr::Roman) => Some("textbf"),
            (true, Some(MSty::Italic), MScr::Roman) => Some("textit"),
            (true, None | Some(MSty::Plain), MScr::SansSerif) => Some("textsf"),
            (true, ..) => {
                self.fits = false;
                return;
            }
            (_, Some(MSty::Plain), MScr::Roman) => Some("mathrm"),
            (_, Some(MSty::Bold), MScr::Roman) => Some("mathbf"),
            (_, Some(MSty::BoldItalic), MScr::Roman) => Some("boldsymbol"),
            (_, _, MScr::DoubleStruck) => Some("mathbb"),
            (_, _, MScr::Script) => Some("mathcal"),
            (_, _, MScr::Fraktur) => Some("mathfrak"),
            (_, _, MScr::SansSerif) => Some("mathsf"),
            (_, _, MScr::Monospace) => Some("mathtt"),
            (_, Some(MSty::Italic), MScr::Roman) => None,
        };
        let Some(command) = command else {
            return self.characters(&run.text);
        };
        self.push("\\");
        self.out.push_str(command);
        self.out.push('{');
        if run.nor {
            self.words(&run.text);
        } else {
            self.characters(&run.text);
        }
        self.out.push('}');
    }

    /// Text in the middle of an equation.
    fn words(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '{' | '}' | '%' | '$' | '#' | '&' | '_' | '~' => self.out.extend(['\\', c]),
                '\\' => self.out.push_str("\\backslash{}"),
                c => self.out.push(c),
            }
        }
    }

    fn characters(&mut self, text: &str) {
        for c in text.chars() {
            let name = match c {
                '{' | '}' | '%' | '$' | '#' | '&' | '_' => {
                    self.out.extend(['\\', c]);
                    continue;
                }
                '\\' => "backslash",
                ' ' => " ",
                '\u{A0}' => {
                    self.out.push('~');
                    continue;
                }
                '\u{2009}' => ",",
                '\u{205F}' => ":",
                '\u{2005}' => ";",
                '\u{2003}' => "quad",
                '→' => "to",
                '−' => {
                    self.out.push('-');
                    continue;
                }
                '′' => {
                    self.out.push('\'');
                    continue;
                }
                c if c.is_ascii() || c == PLACEHOLDER || is_nary_char(c) => {
                    self.push(c.encode_utf8(&mut [0; 4]));
                    continue;
                }
                c => match name_of(c) {
                    Some(name) if symbol(name) == Some(c) && !BUILDS.contains(&name) => name,
                    _ => {
                        self.out.push(c);
                        continue;
                    }
                },
            };
            self.push("\\");
            self.out.push_str(name);
        }
    }
}

/// Names of characters that UnicodeMath builds with and that mean something else in LaTeX.
const BUILDS: [&str; 7] = ["sqrt", "matrix", "of", "above", "below", "box", "rect"];

fn numbered(row: &Arg) -> bool {
    row.iter()
        .any(|n| matches!(n, MNode::Run(r) if !r.lit && !r.nor && r.text.contains('#')))
}

fn centered(col_jc: &[ColJc]) -> bool {
    col_jc.iter().all(|jc| *jc == ColJc::Center)
}

/// Whether the reader stops taking the operand of a sum or an integral here.
fn ends_operand(node: &MNode) -> bool {
    use craft_math::math::MClass;
    matches!(node, MNode::Run(run) if run.text.chars().any(|c| {
        c == '&' || matches!(math_class(c), MClass::Rel | MClass::Bin | MClass::Punct)
    }))
}

fn limits(chr: char, limits: Option<LimLoc>) -> LimLoc {
    limits.unwrap_or(if is_integral(chr) {
        LimLoc::SubSup
    } else {
        LimLoc::UndOvr
    })
}

// ------------------------------------------------------------------- The same, or nearly so

/// How the letters of a run look, without what makes no difference: letters are italic unless
/// said otherwise, and digits and signs never are.
fn style(run: &MRun) -> (bool, Option<MSty>, MScr) {
    let sty = if run.nor {
        run.sty.filter(|sty| *sty != MSty::Plain)
    } else {
        let plain = MRun {
            sty: None,
            ..run.clone()
        };
        run.sty.filter(|_| drawn(run) != drawn(&plain))
    };
    (run.nor, sty, run.scr)
}

/// The letters of a run as they are drawn.
fn drawn(run: &MRun) -> String {
    let (bold, italic) = match run.sty {
        None | Some(MSty::Italic) => (false, true),
        Some(MSty::Plain) => (false, false),
        Some(MSty::Bold) => (true, false),
        Some(MSty::BoldItalic) => (true, true),
    };
    let letters = run.text.chars();
    letters
        .map(|c| math_alnum(c, bold, italic, run.scr))
        .collect()
}

/// The letters and structures of an argument, one by one.
fn units(nodes: &Arg) -> Vec<MNode> {
    let mut units = Vec::with_capacity(nodes.len());
    for node in nodes {
        match node {
            MNode::Run(run) => units.extend(run.text.chars().enumerate().map(|(i, c)| {
                MNode::Run(MRun {
                    text: c.to_string(),
                    // Of the first letter only: a line starts before it.
                    brk: run.brk.filter(|_| i == 0),
                    ..run.clone()
                })
            })),
            node => units.push(node.clone()),
        }
    }
    units
}

/// Whether two equations are the same but for what text can't say.
pub fn same(a: &Arg, b: &Arg) -> bool {
    let (a, b) = (units(a), units(b));
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| same_unit(a, b))
}

fn same_unit(a: &MNode, b: &MNode) -> bool {
    let shapes = match (a, b) {
        (MNode::Run(a), MNode::Run(b)) => {
            let sign = |text: &str| text.replace('−', "-").replace('\'', "′");
            let alike = if a.nor {
                sign(&a.text) == sign(&b.text) && style(a) == style(b)
            } else {
                sign(&drawn(a)) == sign(&drawn(b))
            };
            return alike
                && a.nor == b.nor
                // A `#` that isn't literal numbers the equation.
                && (a.text != "#" || a.lit == b.lit || a.nor);
        }
        (MNode::Frac { kind: a, .. }, MNode::Frac { kind: b, .. }) => a == b,
        (MNode::Script { kind: a, .. }, MNode::Script { kind: b, .. }) => a == b,
        (
            MNode::Rad {
                deg: a,
                deg_hide: a_hides,
                ..
            },
            MNode::Rad {
                deg: b,
                deg_hide: b_hides,
                ..
            },
        ) => (*a_hides || a.is_empty()) == (*b_hides || b.is_empty()),
        (
            MNode::Nary {
                chr: a,
                lim_loc: a_limits,
                sub_hide: a_sub_hides,
                sup_hide: a_sup_hides,
                sub: a_sub,
                sup: a_sup,
                ..
            },
            MNode::Nary {
                chr: b,
                lim_loc: b_limits,
                sub_hide: b_sub_hides,
                sup_hide: b_sup_hides,
                sub: b_sub,
                sup: b_sup,
                ..
            },
        ) => {
            let (no_sub, no_sup) = (
                *a_sub_hides || a_sub.is_empty(),
                *a_sup_hides || a_sup.is_empty(),
            );
            a == b
                && no_sub == (*b_sub_hides || b_sub.is_empty())
                && no_sup == (*b_sup_hides || b_sup.is_empty())
                && ((no_sub && no_sup) || limits(*a, *a_limits) == limits(*b, *b_limits))
        }
        (
            MNode::Delim {
                beg: a_beg,
                end: a_end,
                sep: a_sep,
                elems,
                ..
            },
            MNode::Delim {
                beg: b_beg,
                end: b_end,
                sep: b_sep,
                ..
            },
        ) => {
            let bar = |sep: &Option<char>| sep.map(|c| if c == '│' { '|' } else { c });
            a_beg == b_beg && a_end == b_end && (elems.len() < 2 || bar(a_sep) == bar(b_sep))
        }
        (MNode::Lim { upper: a, .. }, MNode::Lim { upper: b, .. }) => a == b,
        (MNode::Acc { chr: a, .. }, MNode::Acc { chr: b, .. }) => {
            let accent = |c: char| match c {
                '^' => '\u{302}',
                '~' => '\u{303}',
                '→' => '\u{20D7}',
                c => c,
            };
            accent(*a) == accent(*b)
        }
        (MNode::Bar { top: a, .. }, MNode::Bar { top: b, .. }) => a == b,
        (
            MNode::BorderBox {
                hide: a,
                strike: a_strike,
                ..
            },
            MNode::BorderBox {
                hide: b,
                strike: b_strike,
                ..
            },
        ) => a == b && a_strike == b_strike,
        (
            MNode::GroupChr {
                chr: a, top: a_top, ..
            },
            MNode::GroupChr {
                chr: b, top: b_top, ..
            },
        ) => a == b && a_top == b_top,
        (
            MNode::Matrix {
                rows: a,
                col_jc: a_jc,
            },
            MNode::Matrix {
                rows: b,
                col_jc: b_jc,
            },
        ) => {
            let widest = a.iter().map(Vec::len).max().unwrap_or(0);
            let jc = |jc: &[ColJc], i| jc.get(i).copied().unwrap_or_default();
            a.iter().map(Vec::len).eq(b.iter().map(Vec::len))
                && (0..widest).all(|i| jc(a_jc, i) == jc(b_jc, i))
        }
        (
            MNode::Phant {
                show: a,
                zero_wid: a_wid,
                zero_asc: a_asc,
                zero_desc: a_desc,
                ..
            },
            MNode::Phant {
                show: b,
                zero_wid: b_wid,
                zero_asc: b_asc,
                zero_desc: b_desc,
                ..
            },
        ) => (a, a_wid, a_asc, a_desc) == (b, b_wid, b_asc, b_desc),
        (MNode::Func { .. }, MNode::Func { .. })
        | (MNode::Boxed { .. }, MNode::Boxed { .. })
        | (MNode::EqArr { .. }, MNode::EqArr { .. }) => true,
        _ => false,
    };
    shapes
        && child_count(a) == child_count(b)
        && (0..child_count(a)).all(|i| match (child(a, i), child(b, i)) {
            (Some(a), Some(b)) => same(a, b),
            _ => false,
        })
}

// -------------------------------------------------------------- Keeping what wasn't touched

/// The edited equation with everything the person didn't touch taken from the original.
/// `seen` is what the text offered for the original reads as, and `new` what the edited one does.
pub fn weave(original: &Arg, seen: &Arg, new: &Arg) -> Arg {
    let originals = units(original);
    let (seen, new) = (units(seen), units(new));
    let first = first_run(original);
    if originals.len() != seen.len() {
        let mut new = gather(new);
        inherit(&mut new, first.as_ref());
        return new;
    }
    let kept = common(&seen, &new);
    let mut out: Arg = Vec::with_capacity(new.len());
    let beside = originals.iter().find_map(|node| match node {
        MNode::Run(run) => Some(run.clone()),
        _ => None,
    });
    let mut last = beside.or(first);
    let (mut seen_at, mut new_at) = (0, 0);
    for (i, j) in kept.into_iter().chain([(seen.len(), new.len())]) {
        let gap = weave_gap(
            &originals[seen_at..i],
            &seen[seen_at..i],
            &new[new_at..j],
            last.as_ref(),
        );
        out.extend(gap);
        if let Some(original) = originals.get(i) {
            // What is inside a bracket can be smaller than what follows it.
            if let MNode::Run(run) = original {
                last = Some(run.clone());
            }
            out.push(original.clone());
        }
        (seen_at, new_at) = (i + 1, j + 1);
    }
    gather(out)
}

/// Structures that were changed inside, one for one, and everything else as new.
fn weave_gap(originals: &[MNode], seen: &[MNode], new: &[MNode], like: Option<&MRun>) -> Arg {
    let mut from = 0;
    new.iter()
        .map(|node| {
            let kind = std::mem::discriminant(node);
            let old = (!matches!(node, MNode::Run(_)))
                .then(|| (from..seen.len()).find(|i| std::mem::discriminant(&seen[*i]) == kind))
                .flatten();
            let mut node = node.clone();
            if let Some(i) = old {
                from = i + 1;
                weave_node(&originals[i], &seen[i], &mut node);
            }
            let mut one = vec![node];
            let run = originals
                .iter()
                .find_map(|n| first_run(std::slice::from_ref(n)));
            inherit(&mut one, run.as_ref().or(like));
            one.remove(0)
        })
        .collect()
}

fn weave_node(original: &MNode, seen: &MNode, new: &mut MNode) {
    // The arguments by their place: a longer matrix moves the ones after the change, and they
    // only lose their sizes.
    let same_places = child_count(original) == child_count(seen);
    for i in 0..child_count(new) {
        if same_places
            && let (Some(original), Some(seen), Some(new)) =
                (child(original, i), child(seen, i), child_mut(new, i))
        {
            *new = weave(original, seen, new);
        }
    }
    match (original, new) {
        (
            MNode::Delim {
                grow,
                shp_match,
                sep,
                ..
            },
            MNode::Delim {
                grow: new_grow,
                shp_match: new_match,
                sep: new_sep,
                elems,
                ..
            },
        ) => {
            (*new_grow, *new_match) = (*grow, *shp_match);
            if elems.len() < 2 {
                *new_sep = *sep;
            }
        }
        (MNode::Nary { grow, .. }, MNode::Nary { grow: new, .. }) => *new = *grow,
        _ => {}
    }
}

/// The pairs of places that hold the same in both, in order.
fn common(a: &[MNode], b: &[MNode]) -> Vec<(usize, usize)> {
    let start = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let (a_rest, b_rest) = (&a[start..], &b[start..]);
    let end = a_rest
        .iter()
        .rev()
        .zip(b_rest.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a_rest, b_rest) = (&a_rest[..a_rest.len() - end], &b_rest[..b_rest.len() - end]);
    let mut pairs: Vec<_> = (0..start).map(|i| (i, i)).collect();
    let width = b_rest.len() + 1;
    // Longest common subsequence. Of very long changes only both ends are compared.
    if a_rest.len() * b_rest.len() < 250_000 {
        let mut lengths = vec![0_u32; (a_rest.len() + 1) * width];
        for i in (0..a_rest.len()).rev() {
            for j in (0..b_rest.len()).rev() {
                lengths[i * width + j] = if a_rest[i] == b_rest[j] {
                    lengths[(i + 1) * width + j + 1] + 1
                } else {
                    lengths[(i + 1) * width + j].max(lengths[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a_rest.len() && j < b_rest.len() {
            if a_rest[i] == b_rest[j] {
                pairs.push((start + i, start + j));
                (i, j) = (i + 1, j + 1);
            } else if lengths[(i + 1) * width + j] >= lengths[i * width + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    pairs.extend((0..end).map(|i| (a.len() - end + i, b.len() - end + i)));
    pairs
}

fn first_run(nodes: &[MNode]) -> Option<MRun> {
    nodes.iter().find_map(|node| match node {
        MNode::Run(run) => Some(run.clone()),
        node => (0..child_count(node)).find_map(|i| first_run(child(node, i)?)),
    })
}

/// New letters look like the ones around them.
fn inherit(nodes: &mut Arg, like: Option<&MRun>) {
    let Some(like) = like else { return };
    each_run_mut(nodes, &mut |run| {
        run.size = run.size.or(like.size);
        run.color = run.color.or(like.color);
        if run.nor && like.nor && run.font.is_none() {
            run.font.clone_from(&like.font);
        }
    });
}
