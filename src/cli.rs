//! Hand-rolled argument parser that mirrors upstream argparse 0.8.6.
//!
//! Usage errors exit 2 (argparse behaviour); value errors that upstream
//! raises with `sys.exit("error: ...")` exit 1.
//!
//! The shapes that matter, all of them observed on the real argparse:
//!
//! * long options accept any unique prefix, and an ambiguous prefix lists the
//!   candidates in declaration order (`--s could match --sci-float, ...`);
//! * a short cluster is consumed letter by letter, and the first unknown
//!   letter takes the rest of the cluster with it as one extra argument
//!   (`-ax` -> `unrecognized arguments: -x`);
//! * `=` is only a separator, and on an option that takes no value it makes
//!   argparse print `argument -a/--all: ignored explicit argument 'x'`;
//! * `--` ends option parsing, `-` and negative numbers are positionals;
//! * unknown options and surplus positionals are collected and reported
//!   together at the end, after the required-positional check.

use crate::csvw::Quoting;
use crate::port::ConvertOptions;

pub struct Args {
    pub input: String,
    pub opts: ConvertOptions,
}

pub enum Outcome {
    Run(Box<Args>),
    Version,
    Help,
    /// Exit code 2 with the argparse-style message on stderr.
    Usage(String),
    /// Exit code 1 with an `error: ...` message.
    Fatal(String),
}

/// The usage line, assembled the way argparse does it: one part per option,
/// wrapped at 80 columns with the continuation aligned under the first part.
const USAGE_PARTS: &[&str] = &[
    "[-h]",
    "[-v]",
    "[-a]",
    "[-c OUTPUTENCODING]",
    "[-d DELIMITER]",
    "[--hyperlinks]",
    "[-e]",
    "[--no-line-breaks]",
    "[-E EXCLUDE_SHEET_PATTERN [EXCLUDE_SHEET_PATTERN ...]]",
    "[-f DATEFORMAT]",
    "[-t TIMEFORMAT]",
    "[--floatformat FLOATFORMAT]",
    "[--sci-float]",
    "[-I INCLUDE_SHEET_PATTERN [INCLUDE_SHEET_PATTERN ...]]",
    "[--exclude_hidden_sheets]",
    "[--ignore-formats IGNORE_FORMATS [IGNORE_FORMATS ...]]",
    "[-l LINETERMINATOR]",
    "[-m]",
    "[-n SHEETNAME]",
    "[-i]",
    "[--skipemptycolumns]",
    "[-p SHEETDELIMITER]",
    "[-q QUOTING]",
    "[-s SHEETID]",
    "[--include-hidden-rows]",
    "[--continue-on-error]",
    "[--ignore-percentage]",
    "xlsxfile",
    "[outfile]",
];

/// argparse asks the terminal for its width and keeps two columns spare; with
/// no terminal it gets 80, so the default usable width is 78.
fn usage_width() -> usize {
    std::env::var("COLUMNS")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|w| *w > 20)
        .map(|w| w - 2)
        .unwrap_or(78)
}

pub fn usage(prog: &str) -> String {
    let prefix = format!("usage: {prog} ");
    let indent = " ".repeat(prefix.len());
    let width_limit = usage_width();
    let mut out = prefix.clone();
    let mut width = prefix.len();
    for (i, part) in USAGE_PARTS.iter().enumerate() {
        if i == 0 {
            out.push_str(part);
            width += part.len();
            continue;
        }
        // argparse starts the positional group on a line of its own.
        if part.starts_with("xlsxfile") {
            out.push('\n');
            out.push_str(&indent);
            out.push_str(part);
            width = indent.len() + part.len();
            continue;
        }
        if width + 1 + part.len() > width_limit {
            out.push('\n');
            out.push_str(&indent);
            out.push_str(part);
            width = indent.len() + part.len();
        } else {
            out.push(' ');
            out.push_str(part);
            width += 1 + part.len();
        }
    }
    out.push('\n');
    out
}

/// `xlsx2csv.py: error: ...` -- argparse prefixes the offending program name.
pub fn error_line(prog: &str, msg: &str) -> String {
    format!("{prog}: error: {msg}\n")
}

/// What an option does when it is seen.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Help,
    Version,
    /// A flag: takes no value, so `=` on it is an error.
    Flag,
    /// Exactly one value.
    One,
    /// `nargs='+'`: one or more values.
    Many,
}

struct Opt {
    long: &'static str,
    short: Option<char>,
    kind: Kind,
    /// How argparse names the option in an error: every spelling it has,
    /// joined by `/` (`-a/--all`). Upstream declares `--hyperlinks` and
    /// `--no-line-breaks` twice, so their labels repeat the name.
    label: &'static str,
}

/// Declaration order matters: it decides the order of the candidates in an
/// ambiguous-prefix error, and the order of the usage line's option groups.
const OPTIONS: &[Opt] = &[
    Opt {
        long: "--help",
        short: Some('h'),
        kind: Kind::Help,
        label: "-h/--help",
    },
    Opt {
        long: "--version",
        short: Some('v'),
        kind: Kind::Version,
        label: "-v/--version",
    },
    Opt {
        long: "--all",
        short: Some('a'),
        kind: Kind::Flag,
        label: "-a/--all",
    },
    Opt {
        long: "--outputencoding",
        short: Some('c'),
        kind: Kind::One,
        label: "-c/--outputencoding",
    },
    Opt {
        long: "--delimiter",
        short: Some('d'),
        kind: Kind::One,
        label: "-d/--delimiter",
    },
    Opt {
        long: "--hyperlinks",
        short: None,
        kind: Kind::Flag,
        label: "--hyperlinks/--hyperlinks",
    },
    Opt {
        long: "--escape",
        short: Some('e'),
        kind: Kind::Flag,
        label: "-e/--escape",
    },
    Opt {
        long: "--no-line-breaks",
        short: None,
        kind: Kind::Flag,
        label: "--no-line-breaks/--no-line-breaks",
    },
    Opt {
        long: "--exclude_sheet_pattern",
        short: Some('E'),
        kind: Kind::Many,
        label: "-E/--exclude_sheet_pattern",
    },
    Opt {
        long: "--dateformat",
        short: Some('f'),
        kind: Kind::One,
        label: "-f/--dateformat",
    },
    Opt {
        long: "--timeformat",
        short: Some('t'),
        kind: Kind::One,
        label: "-t/--timeformat",
    },
    Opt {
        long: "--floatformat",
        short: None,
        kind: Kind::One,
        label: "--floatformat",
    },
    Opt {
        long: "--sci-float",
        short: None,
        kind: Kind::Flag,
        label: "--sci-float",
    },
    Opt {
        long: "--include_sheet_pattern",
        short: Some('I'),
        kind: Kind::Many,
        label: "-I/--include_sheet_pattern",
    },
    Opt {
        long: "--exclude_hidden_sheets",
        short: None,
        kind: Kind::Flag,
        label: "--exclude_hidden_sheets",
    },
    Opt {
        long: "--ignore-formats",
        short: None,
        kind: Kind::Many,
        label: "--ignore-formats",
    },
    Opt {
        long: "--lineterminator",
        short: Some('l'),
        kind: Kind::One,
        label: "-l/--lineterminator",
    },
    Opt {
        long: "--merge-cells",
        short: Some('m'),
        kind: Kind::Flag,
        label: "-m/--merge-cells",
    },
    Opt {
        long: "--sheetname",
        short: Some('n'),
        kind: Kind::One,
        label: "-n/--sheetname",
    },
    Opt {
        long: "--ignoreempty",
        short: Some('i'),
        kind: Kind::Flag,
        label: "-i/--ignoreempty",
    },
    Opt {
        long: "--skipemptycolumns",
        short: None,
        kind: Kind::Flag,
        label: "--skipemptycolumns",
    },
    Opt {
        long: "--sheetdelimiter",
        short: Some('p'),
        kind: Kind::One,
        label: "-p/--sheetdelimiter",
    },
    Opt {
        long: "--quoting",
        short: Some('q'),
        kind: Kind::One,
        label: "-q/--quoting",
    },
    Opt {
        long: "--sheet",
        short: Some('s'),
        kind: Kind::One,
        label: "-s/--sheet",
    },
    Opt {
        long: "--include-hidden-rows",
        short: None,
        kind: Kind::Flag,
        label: "--include-hidden-rows",
    },
    Opt {
        long: "--continue-on-error",
        short: None,
        kind: Kind::Flag,
        label: "--continue-on-error",
    },
    Opt {
        long: "--ignore-percentage",
        short: None,
        kind: Kind::Flag,
        label: "--ignore-percentage",
    },
];

enum Resolution {
    Found(&'static Opt),
    Unknown,
    Ambiguous(String),
}

/// argparse's `_get_option_tuples`: an exact spelling wins, then any unique
/// prefix, then the ambiguity list in declaration order.
fn resolve_long(given: &str) -> Resolution {
    if let Some(opt) = OPTIONS.iter().find(|opt| opt.long == given) {
        return Resolution::Found(opt);
    }
    let matches: Vec<&'static Opt> = OPTIONS
        .iter()
        .filter(|opt| opt.long.starts_with(given))
        .collect();
    match matches.len() {
        1 => Resolution::Found(matches[0]),
        0 => Resolution::Unknown,
        _ => {
            let names: Vec<&str> = matches.iter().map(|opt| opt.long).collect();
            Resolution::Ambiguous(format!(
                "ambiguous option: {given} could match {}",
                names.join(", ")
            ))
        }
    }
}

fn find_short(c: char) -> Option<&'static Opt> {
    OPTIONS.iter().find(|opt| opt.short == Some(c))
}

/// Looks like a flag or an option, so it cannot be swallowed as a value.
fn is_option_like(arg: &str) -> bool {
    if arg == "-" || !arg.starts_with('-') {
        return false;
    }
    if is_negative_number(arg) {
        return false;
    }
    true
}

/// `-1`, `-1.5`: argparse keeps these as positionals because no option looks
/// like a negative number.
fn is_negative_number(arg: &str) -> bool {
    let rest = match arg.strip_prefix('-') {
        Some(rest) => rest,
        None => return false,
    };
    if rest.is_empty() {
        return false;
    }
    if rest == "." {
        return false;
    }
    let mut seen_dot = false;
    let mut digits = 0;
    for c in rest.chars() {
        if c.is_ascii_digit() {
            digits += 1;
        } else if c == '.' && !seen_dot {
            seen_dot = true;
        } else {
            return false;
        }
    }
    digits > 0
}

struct State {
    opts: ConvertOptions,
    all: bool,
    sheet_id: i64,
    delimiter: String,
    quoting: String,
    lineterminator: String,
    sheet_delimiter: String,
    include_hidden_rows: bool,
    output_encoding: String,
    positionals: Vec<String>,
    extras: Vec<String>,
    /// argparse fills the positional pattern one *run* at a time, a run being
    /// the bare arguments between option tokens. Once `xlsxfile` has been
    /// assigned, the next run has nowhere to go: `FILE -q all OUT.csv` is
    /// `unrecognized arguments: OUT.csv`, not "the outfile".
    run_break: bool,
}

impl State {
    fn new() -> Self {
        State {
            opts: ConvertOptions::default(),
            all: false,
            sheet_id: 1,
            delimiter: ",".to_string(),
            quoting: "minimal".to_string(),
            lineterminator: "\n".to_string(),
            sheet_delimiter: "--------".to_string(),
            include_hidden_rows: false,
            output_encoding: "utf-8".to_string(),
            positionals: Vec::new(),
            extras: Vec::new(),
            run_break: false,
        }
    }

    /// Place one bare argument the way argparse does: inside a run the slots
    /// fill up, after an option has closed the run the extras are collected.
    fn push_positional(&mut self, arg: String) {
        if self.run_break && !self.positionals.is_empty() {
            self.extras.push(arg);
        } else {
            self.positionals.push(arg);
            self.run_break = false;
        }
    }

    /// Store the values of one option. Upstream tests several options with
    /// `if <option>:`, so an empty string is the same as not passing the flag.
    fn apply(&mut self, opt: &'static Opt, values: Vec<String>) -> Result<(), Outcome> {
        let mut values = values.into_iter();
        let mut first = || values.next().unwrap_or_default();
        match opt.long {
            "--all" => self.all = true,
            "--escape" => self.opts.escape_strings = true,
            "--ignoreempty" => self.opts.include_empty = true,
            "--skipemptycolumns" => self.opts.skip_empty_columns = true,
            "--sci-float" => self.opts.scifloat = true,
            "--ignore-percentage" => self.opts.ignore_percentage = true,
            "--exclude_hidden_sheets" => self.opts.exclude_hidden_sheets = true,
            "--include-hidden-rows" => self.include_hidden_rows = true,
            "--hyperlinks" => self.opts.hyperlinks = true,
            "--continue-on-error" => self.opts.continue_on_error = true,
            "--merge-cells" => self.opts.merge_cells = true,
            "--no-line-breaks" => self.opts.no_line_breaks = true,
            "--exclude_sheet_pattern" => self.opts.exclude_patterns = values.collect(),
            "--include_sheet_pattern" => self.opts.include_patterns = values.collect(),
            "--ignore-formats" => self.opts.ignore_formats = values.collect(),
            "--outputencoding" => self.output_encoding = first(),
            "--delimiter" => self.delimiter = first(),
            "--dateformat" => {
                let v = first();
                if !v.is_empty() {
                    self.opts.dateformat = Some(v);
                }
            }
            "--timeformat" => {
                let v = first();
                if !v.is_empty() {
                    self.opts.timeformat = v;
                }
            }
            "--floatformat" => {
                let v = first();
                if !v.is_empty() {
                    self.opts.floatformat = Some(v);
                }
            }
            "--lineterminator" => self.lineterminator = first(),
            "--sheetname" => {
                let v = first();
                if !v.is_empty() {
                    self.opts.sheet_name = Some(v);
                }
            }
            "--sheetdelimiter" => self.sheet_delimiter = first(),
            "--quoting" => self.quoting = first(),
            "--sheet" => {
                let v = first();
                match v.trim().parse::<i64>() {
                    Ok(n) => self.sheet_id = n,
                    Err(_) => {
                        return Err(Outcome::Usage(format!(
                            "argument {}: invalid int value: '{v}'",
                            opt.label
                        )))
                    }
                }
            }
            // --help/--version never reach here: parse() returns before.
            other => unreachable!("option {other} has no handler"),
        }
        Ok(())
    }
}

fn ignored_explicit(label: &str, value: &str) -> Outcome {
    Outcome::Usage(format!(
        "argument {label}: ignored explicit argument '{value}'"
    ))
}

pub fn parse(argv: &[String]) -> Outcome {
    let mut state = State::new();
    let mut i = 0;
    let mut literal = false;
    while i < argv.len() {
        let arg = &argv[i];
        i += 1;
        if literal {
            state.push_positional(arg.clone());
            continue;
        }
        if arg == "--" {
            literal = true;
            continue;
        }
        if arg == "-" || !arg.starts_with('-') || is_negative_number(arg) {
            state.push_positional(arg.clone());
            continue;
        }
        state.run_break = true;
        if let Some(rest) = arg.strip_prefix("--") {
            let (given, inline) = match rest.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (rest, None),
            };
            let written = format!("--{given}");
            let opt = match resolve_long(&written) {
                Resolution::Found(opt) => opt,
                Resolution::Unknown => {
                    // argparse keeps the argument as typed, `=value` included.
                    state.extras.push(arg.clone());
                    continue;
                }
                Resolution::Ambiguous(message) => return Outcome::Usage(message),
            };
            match opt.kind {
                Kind::Help => {
                    if let Some(value) = inline {
                        return ignored_explicit(opt.label, value);
                    }
                    return Outcome::Help;
                }
                Kind::Version => {
                    if let Some(value) = inline {
                        return ignored_explicit(opt.label, value);
                    }
                    return Outcome::Version;
                }
                Kind::Flag => {
                    if let Some(value) = inline {
                        return ignored_explicit(opt.label, value);
                    }
                    if let Err(outcome) = state.apply(opt, Vec::new()) {
                        return outcome;
                    }
                }
                Kind::One => {
                    let value = match inline {
                        Some(value) => value.to_string(),
                        None => match next_value(argv, &mut i) {
                            Some(value) => value,
                            None => {
                                return Outcome::Usage(format!(
                                    "argument {}: expected one argument",
                                    opt.label
                                ))
                            }
                        },
                    };
                    if let Err(outcome) = state.apply(opt, vec![value]) {
                        return outcome;
                    }
                }
                Kind::Many => match inline {
                    Some(value) => {
                        if let Err(outcome) = state.apply(opt, vec![value.to_string()]) {
                            return outcome;
                        }
                    }
                    None => {
                        let values = next_many(argv, &mut i);
                        if values.is_empty() {
                            return Outcome::Usage(format!(
                                "argument {}: expected at least one argument",
                                opt.label
                            ));
                        }
                        if let Err(outcome) = state.apply(opt, values) {
                            return outcome;
                        }
                    }
                },
            }
            continue;
        }
        // A short cluster: letters are consumed one at a time.
        let chars: Vec<char> = arg.chars().collect();
        let mut index = 1;
        while index < chars.len() {
            let letter = chars[index];
            let opt = match find_short(letter) {
                Some(opt) => opt,
                None => {
                    // argparse reports the rest of the cluster as one extra.
                    let rest: String = chars[index..].iter().collect();
                    state.extras.push(format!("-{rest}"));
                    break;
                }
            };
            index += 1;
            let rest: String = chars[index..].iter().collect();
            match opt.kind {
                Kind::Help | Kind::Version => {
                    if let Some(value) = rest.strip_prefix('=') {
                        return ignored_explicit(opt.label, value);
                    }
                    return if opt.kind == Kind::Help {
                        Outcome::Help
                    } else {
                        Outcome::Version
                    };
                }
                Kind::Flag => {
                    // `-a=x`: the `=` belongs to this flag, so argparse refuses
                    // the value instead of reading `=x` as more letters.
                    if let Some(value) = rest.strip_prefix('=') {
                        return ignored_explicit(opt.label, value);
                    }
                    if let Err(outcome) = state.apply(opt, Vec::new()) {
                        return outcome;
                    }
                }
                Kind::One => {
                    let value = if let Some(value) = rest.strip_prefix('=') {
                        value.to_string()
                    } else if !rest.is_empty() {
                        rest
                    } else {
                        match next_value(argv, &mut i) {
                            Some(value) => value,
                            None => {
                                return Outcome::Usage(format!(
                                    "argument {}: expected one argument",
                                    opt.label
                                ))
                            }
                        }
                    };
                    if let Err(outcome) = state.apply(opt, vec![value]) {
                        return outcome;
                    }
                    index = chars.len();
                }
                Kind::Many => {
                    let values: Vec<String> = if let Some(value) = rest.strip_prefix('=') {
                        vec![value.to_string()]
                    } else if !rest.is_empty() {
                        vec![rest]
                    } else {
                        next_many(argv, &mut i)
                    };
                    if values.is_empty() {
                        return Outcome::Usage(format!(
                            "argument {}: expected at least one argument",
                            opt.label
                        ));
                    }
                    if let Err(outcome) = state.apply(opt, values) {
                        return outcome;
                    }
                    index = chars.len();
                }
            }
        }
    }

    // argparse checks the required positionals first, then reports everything
    // it could not place in one `unrecognized arguments` line.
    if state.positionals.is_empty() {
        return Outcome::Usage("the following arguments are required: xlsxfile".to_string());
    }
    if state.positionals.len() > 2 {
        state.extras.extend(state.positionals.split_off(2));
    }
    if !state.extras.is_empty() {
        return Outcome::Usage(format!(
            "unrecognized arguments: {}",
            state.extras.join(" ")
        ));
    }

    let lineterminator = match state.lineterminator.as_str() {
        "\n" => "\n".to_string(),
        "\\n" => "\n".to_string(),
        "\\r" => "\r".to_string(),
        "\\r\\n" => "\r\n".to_string(),
        _ => return Outcome::Fatal("error: invalid line terminator".to_string()),
    };
    let delimiter = match parse_delimiter(&state.delimiter) {
        Ok(c) => c,
        Err(e) => return e,
    };
    let quoting = match state.quoting.as_str() {
        "none" => Quoting::None,
        "minimal" => Quoting::Minimal,
        "nonnumeric" => Quoting::NonNumeric,
        "all" => Quoting::All,
        _ => return Outcome::Fatal("error: invalid quoting".to_string()),
    };
    let sheet_delimiter = match parse_sheet_delimiter(&state.sheet_delimiter) {
        Ok(s) => s,
        Err(e) => return e,
    };

    let mut opts = state.opts;
    opts.sheet_id = if state.all {
        0
    } else {
        state.sheet_id.max(0) as u32
    };
    opts.out_path = state.positionals.get(1).cloned();
    opts.delimiter = delimiter;
    opts.lineterminator = lineterminator;
    opts.quoting = quoting;
    opts.sheet_delimiter = sheet_delimiter;
    opts.skip_hidden_rows = !state.include_hidden_rows;
    // Upstream only passes the codec to `open(...)` for the output file;
    // `sys.stdout` keeps its own encoding, so the flag is a no-op there.
    if state.output_encoding != "utf-8" {
        opts.output_encoding = Some(state.output_encoding);
    }
    Outcome::Run(Box::new(Args {
        input: state.positionals[0].clone(),
        opts,
    }))
}

/// One value: inline, or the next token when it does not look like an option.
fn next_value(argv: &[String], i: &mut usize) -> Option<String> {
    let candidate = argv.get(*i)?;
    if is_option_like(candidate) {
        return None;
    }
    *i += 1;
    Some(candidate.clone())
}

/// `nargs='+'`: values up to the next option token.
fn next_many(argv: &[String], i: &mut usize) -> Vec<String> {
    let mut out = Vec::new();
    while let Some(candidate) = argv.get(*i) {
        if is_option_like(candidate) {
            break;
        }
        out.push(candidate.clone());
        *i += 1;
    }
    out
}

fn parse_delimiter(spec: &str) -> Result<char, Outcome> {
    let chars: Vec<char> = spec.chars().collect();
    if chars.len() == 1 {
        return Ok(chars[0]);
    }
    if spec == "tab" || spec == "\\t" {
        return Ok('\t');
    }
    if spec == "comma" {
        return Ok(',');
    }
    if let Some(rest) = spec.strip_prefix('x') {
        if let Some(c) = code_point(rest) {
            return Ok(c);
        }
    }
    if spec == "fs" || spec == "FS" {
        return Ok('\u{1c}');
    }
    Err(Outcome::Fatal("error: invalid delimiter".to_string()))
}

fn parse_sheet_delimiter(spec: &str) -> Result<String, Outcome> {
    if spec == "--------" || spec.is_empty() {
        return Ok(spec.to_string());
    }
    if spec == "\\f" {
        return Ok("\u{0c}".to_string());
    }
    if let Some(rest) = spec.strip_prefix('x') {
        if let Some(c) = code_point(rest) {
            return Ok(c.to_string());
        }
    }
    Err(Outcome::Fatal("error: invalid sheet delimiter".to_string()))
}

fn code_point(s: &str) -> Option<char> {
    let n: u32 = s.parse().ok()?;
    char::from_u32(n)
}

/// Entry point used by `src/bin/main.rs`: parse, dispatch, return the exit code.
///
/// The program name reaches stderr exactly as argparse would print it, so a
/// byte comparison with upstream only differs in that name (and in `argv[0]`
/// under a different binary name it legitimately does).
pub fn run() -> i32 {
    let mut raw = std::env::args_os();
    let prog = raw
        .next()
        .map(|p| {
            let s = p.to_string_lossy().into_owned();
            s.rsplit(['/', '\\']).next().unwrap_or(&s).to_string()
        })
        .unwrap_or_else(|| "xlsx2csv-rs".to_string());
    let argv: Vec<String> = raw.map(|a| a.to_string_lossy().into_owned()).collect();
    match parse(&argv) {
        Outcome::Help => {
            print!("{}", usage(&prog));
            0
        }
        Outcome::Version => {
            println!("{}", crate::UPSTREAM_VERSION);
            0
        }
        Outcome::Usage(msg) => {
            // argparse prints the usage block first, then `prog: error: ...`.
            eprint!("{}", usage(&prog));
            eprint!("{}", error_line(&prog, &msg));
            2
        }
        Outcome::Fatal(msg) => {
            // Upstream raises these with `sys.exit(str(e) + "\n")`, and
            // `sys.exit` adds a newline of its own: two blank lines of slack.
            eprintln!("{msg}\n");
            1
        }
        Outcome::Run(args) => match crate::port::run(&args.input, &args.opts) {
            Ok(()) => 0,
            Err(e) => {
                // `-n <name>` is the one upstream path that writes its own
                // newline (`sys.stderr.write(...)`) instead of going through
                // `sys.exit(str(e) + "\n")`, so it prints a single newline.
                if matches!(e, crate::errors::PortError::SheetNameNotFound(_)) {
                    eprintln!("{e}");
                } else {
                    eprintln!("{e}\n");
                }
                e.exit_code()
            }
        },
    }
}
