//! Our rules of a scene, read from the program's text: every frame is a pure function of time and
//! nothing comes from the network. This is a lint for the maker, not the protection: the cage of
//! [`crate::cage`] and the `hyperframes` tool adapter provide that.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub file: String,
    pub line: u32,
    pub message: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.message)
    }
}

/// What the scan of a program collects.
#[derive(Default)]
struct Scan {
    findings: Vec<Finding>,
    /// Some script sets `window.film` with a `seek`.
    seek: bool,
}

struct Source<'s> {
    file: &'s str,
    scan: &'s mut Scan,
}

impl Source<'_> {
    fn found(&mut self, line: u32, message: impl Into<String>) {
        let finding = Finding {
            file: self.file.to_owned(),
            line,
            message: message.into(),
        };
        if !self.scan.findings.contains(&finding) {
            self.scan.findings.push(finding);
        }
    }
}

/// Whether a text names an address of the network. XML namespaces are names, not addresses.
fn is_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let schemed = ["http://", "https://", "ws://", "wss://", "ftp://"]
        .iter()
        .any(|scheme| {
            lower
                .match_indices(scheme)
                .any(|(at, _)| !lower[at..].starts_with("http://www.w3.org/"))
        });
    // `//host.tld/…`, the address without a scheme.
    let relative = lower.strip_prefix("//").is_some_and(|rest| {
        let host = rest.split('/').next().unwrap_or_default();
        host.contains('.')
            && host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-:".contains(&c))
    });
    schemed || relative
}

#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    Text(String),
    Sign(char),
}

/// Splits JavaScript into words, strings and signs, without comments. It knows enough of the
/// language not to be misled by quotes inside comments, regular expressions and templates.
struct Lexer<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    line: u32,
    tokens: Vec<(u32, Token)>,
}

impl Lexer<'_> {
    fn next(&mut self) -> Option<char> {
        let c = self.chars.next();
        if c == Some('\n') {
            self.line += 1;
        }
        c
    }

    fn push(&mut self, line: u32, token: Token) {
        self.tokens.push((line, token));
    }

    /// Whether a `/` here starts a regular expression and not a division.
    fn regex_may_start(&self) -> bool {
        match self.tokens.last() {
            None => true,
            Some((_, Token::Sign(c))) => "(,=:[!&|?{};+-*%<>~^}".contains(*c),
            Some((_, Token::Word(w))) => matches!(
                w.as_str(),
                "return"
                    | "typeof"
                    | "case"
                    | "do"
                    | "else"
                    | "in"
                    | "of"
                    | "new"
                    | "delete"
                    | "void"
                    | "throw"
                    | "instanceof"
                    | "yield"
                    | "await"
            ),
            Some((_, Token::Text(_))) => false,
        }
    }

    fn quoted(&mut self, quote: char) {
        let line = self.line;
        let mut text = String::new();
        while let Some(c) = self.next() {
            match c {
                '\\' => text.extend(self.next()),
                c if c == quote => break,
                // A template's `${…}` is code again.
                '$' if quote == '`' && self.chars.peek() == Some(&'{') => {
                    self.next();
                    self.code(true);
                }
                c => text.push(c),
            }
        }
        self.push(line, Token::Text(text));
    }

    /// Code to the end, or to the `}` that closes the `${` of a template.
    fn code(&mut self, inside_template: bool) {
        let mut depth = 0_u32;
        while let Some(c) = self.next() {
            let line = self.line;
            match c {
                '"' | '\'' | '`' => self.quoted(c),
                '/' if self.chars.peek() == Some(&'/') => {
                    while self.next().is_some_and(|c| c != '\n') {}
                }
                '/' if self.chars.peek() == Some(&'*') => {
                    self.next();
                    let mut star = false;
                    while let Some(c) = self.next() {
                        if star && c == '/' {
                            break;
                        }
                        star = c == '*';
                    }
                }
                '/' if self.regex_may_start() => {
                    let mut class = false;
                    while let Some(c) = self.next() {
                        match c {
                            '\\' => drop(self.next()),
                            '[' => class = true,
                            ']' => class = false,
                            '\n' => break,
                            '/' if !class => break,
                            _ => {}
                        }
                    }
                    self.push(line, Token::Text(String::new()));
                }
                '{' => {
                    depth += 1;
                    self.push(line, Token::Sign(c));
                }
                '}' if inside_template && depth == 0 => return,
                '}' => {
                    depth = depth.saturating_sub(1);
                    self.push(line, Token::Sign(c));
                }
                c if c.is_alphanumeric() || c == '_' || c == '$' => {
                    let mut word = String::from(c);
                    while let Some(&c) = self.chars.peek() {
                        if !(c.is_alphanumeric() || c == '_' || c == '$') {
                            break;
                        }
                        word.push(c);
                        self.next();
                    }
                    self.push(line, Token::Word(word));
                }
                c if c.is_whitespace() => {}
                c => self.push(line, Token::Sign(c)),
            }
        }
    }
}

fn javascript(source: &mut Source<'_>, text: &str, first_line: u32) {
    let mut lexer = Lexer {
        chars: text.chars().peekable(),
        line: first_line,
        tokens: Vec::new(),
    };
    lexer.code(false);
    let tokens = lexer.tokens;
    let word = |i: usize| match tokens.get(i) {
        Some((_, Token::Word(w))) => w.as_str(),
        _ => "",
    };
    let sign = |i: usize, c: char| matches!(tokens.get(i), Some((_, Token::Sign(s))) if *s == c);
    // The words of a member chain before position `i`: `a.b.` gives `b`, then `a`.
    let owner = |i: usize| {
        if i >= 2 && sign(i - 1, '.') {
            word(i - 2)
        } else {
            ""
        }
    };
    let dotted = |i: usize| i >= 1 && sign(i - 1, '.');
    let mut sets_film = false;
    let mut has_seek = false;
    for (i, (line, token)) in tokens.iter().enumerate() {
        let line = *line;
        let w = match token {
            Token::Text(t) => {
                if is_address(t) {
                    source.found(line, "an address of the network");
                }
                continue;
            }
            Token::Word(w) => w.as_str(),
            Token::Sign(_) => continue,
        };
        has_seek |= w == "seek";
        // `window.film = …` and `window.film.seek = …`.
        if w == "film" && owner(i) == "window" {
            sets_film |=
                sign(i + 1, '=') || (sign(i + 1, '.') && word(i + 2) == "seek" && sign(i + 3, '='));
        }
        let why = match w {
            "random" if owner(i) == "Math" => "Math.random: a frame is a pure function of time",
            "getRandomValues" | "randomUUID" => "chance: a frame is a pure function of time",
            "Date" if !dotted(i) || matches!(owner(i), "window" | "globalThis" | "self") => {
                "Date: a scene knows only the time it is given"
            }
            "now" if owner(i) == "performance" => {
                "performance.now: a scene knows only the time it is given"
            }
            "setTimeout" | "setInterval" | "setImmediate" | "requestIdleCallback" => "a timer",
            "requestAnimationFrame" => "requestAnimationFrame: the engine asks for each frame",
            "animate" if dotted(i) && sign(i + 1, '(') => "an animation that runs by itself",
            "fetch" if !dotted(i) && sign(i + 1, '(') => "fetch: nothing is loaded while drawing",
            "XMLHttpRequest" | "WebSocket" | "EventSource" | "sendBeacon" | "importScripts" => {
                "the network"
            }
            w if owner(i) == "style"
                && (w.starts_with("transition") || w.starts_with("animation")) =>
            {
                "a CSS transition or animation"
            }
            _ => continue,
        };
        source.found(line, why);
    }
    source.scan.seek |= sets_film && has_seek;
}

fn css(source: &mut Source<'_>, text: &str, first_line: u32) {
    // Comments out, lines kept.
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("/*") {
        clean.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let end = after.find("*/").map_or(after.len(), |e| e + 2);
        clean.extend(after[..end].chars().filter(|c| *c == '\n'));
        rest = &after[end..];
    }
    clean.push_str(rest);
    for (n, line) in (first_line..).zip(clean.lines()) {
        if is_address(line) || line.contains("url(//") {
            source.found(n, "an address of the network");
        }
    }
    let mut line = first_line;
    let mut word = String::new();
    // The sign before the current word: a property follows `{`, `;`, `}` or the start.
    let mut before = ';';
    let mut pending: Option<(u32, String)> = None;
    for c in clean.chars().chain([' ']) {
        if c.is_alphanumeric() || matches!(c, '-' | '_' | '@' | '.' | '#') {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            let name = word.to_ascii_lowercase();
            let plain = ["-webkit-", "-moz-", "-o-"]
                .iter()
                .find_map(|p| name.strip_prefix(p))
                .unwrap_or(&name);
            if name.starts_with('@') && name.ends_with("keyframes") {
                source.found(line, "@keyframes: an animation that runs by itself");
            }
            let property = ["transition", "animation"]
                .iter()
                .any(|p| plain == *p || plain.strip_prefix(p).is_some_and(|r| r.starts_with('-')));
            pending = (property && matches!(before, ';' | '{' | '}')).then(|| (line, name.clone()));
            before = ' ';
            word.clear();
        }
        if c == ':'
            && let Some((at, name)) = pending.take()
        {
            source.found(
                at,
                format!("CSS {name}: a frame is a pure function of time"),
            );
        }
        if !c.is_whitespace() {
            before = c;
            pending = None;
        }
        if c == '\n' {
            line += 1;
        }
    }
}

/// HTML and SVG: scripts, styles, the attributes that hold either, and addresses.
fn markup(source: &mut Source<'_>, text: &str) {
    let lower = text.to_ascii_lowercase();
    let line_of = |at: usize| 1 + text[..at].matches('\n').count() as u32;
    let mut at = 0;
    while let Some(found) = lower[at..].find('<') {
        let start = at + found;
        if lower[start..].starts_with("<!--") {
            at = lower[start..]
                .find("-->")
                .map_or(lower.len(), |e| start + e + 3);
            continue;
        }
        let bytes = lower.as_bytes();
        let mut i = start + 1;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || b"-:!/?".contains(&bytes[i]))
        {
            i += 1;
        }
        let name = &lower[start + 1..i];
        if name.is_empty() {
            at = start + 1;
            continue;
        }
        if matches!(
            name,
            "animate" | "animatetransform" | "animatemotion" | "set"
        ) {
            source.found(
                line_of(start),
                format!("<{name}>: an animation that runs by itself"),
            );
        }
        let mut kind = "";
        // The attributes, to the `>` of this tag.
        while i < bytes.len() && bytes[i] != b'>' {
            if bytes[i].is_ascii_whitespace() || bytes[i] == b'/' {
                i += 1;
                continue;
            }
            let from = i;
            i += 1;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && !b"=>/".contains(&bytes[i])
            {
                i += 1;
            }
            let attribute = lower.get(from..i).unwrap_or_default();
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() || bytes[i] != b'=' {
                continue;
            }
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let (value_from, value_to) = match bytes.get(i) {
                Some(&q @ (b'"' | b'\'')) => {
                    let from = i + 1;
                    let to = bytes[from..]
                        .iter()
                        .position(|&b| b == q)
                        .map_or(bytes.len(), |p| from + p);
                    i = (to + 1).min(bytes.len());
                    (from, to)
                }
                _ => {
                    let from = i;
                    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                        i += 1;
                    }
                    (from, i)
                }
            };
            let value = text.get(value_from..value_to).unwrap_or_default();
            let line = line_of(value_from);
            match attribute {
                "style" => css(source, value, line),
                "type" => kind = lower.get(value_from..value_to).unwrap_or_default(),
                a if a.starts_with("on") => javascript(source, value, line),
                a if a.starts_with("xmlns") => {}
                _ if is_address(value.trim()) => source.found(line, "an address of the network"),
                _ => {}
            }
        }
        i = (i + 1).min(bytes.len());
        if matches!(name, "script" | "style") {
            let close = format!("</{name}");
            let end = lower[i..].find(&close).map_or(lower.len(), |e| i + e);
            let body = text.get(i..end).unwrap_or_default();
            if name == "style" {
                css(source, body, line_of(i));
            } else if kind.is_empty() || kind.contains("javascript") || kind == "module" {
                javascript(source, body, line_of(i));
            }
            i = end;
        }
        at = i;
    }
}

/// Every broken rule of the program. `words.js` is data, and `design.js` is ours.
pub fn check(files: &BTreeMap<String, Vec<u8>>) -> Vec<Finding> {
    let mut scan = Scan::default();
    for (file, bytes) in files {
        let ending = file
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if matches!(file.as_str(), "words.js" | "design.js")
            || !matches!(
                ending.as_str(),
                "js" | "mjs" | "css" | "html" | "htm" | "svg"
            )
        {
            continue;
        }
        let text = String::from_utf8_lossy(bytes);
        let mut source = Source {
            file,
            scan: &mut scan,
        };
        match ending.as_str() {
            "js" | "mjs" => javascript(&mut source, &text, 1),
            "css" => css(&mut source, &text, 1),
            _ => markup(&mut source, &text),
        }
    }
    if !scan.seek {
        scan.findings.push(Finding {
            file: "index.html".to_owned(),
            line: 1,
            message: "no script sets window.film = { seek(t) }".to_owned(),
        });
    }
    scan.findings
}
