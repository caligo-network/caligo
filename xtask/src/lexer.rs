#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    CSharp,
    C,
    Shell,
    Toml,
    Yaml,
    Tamarin,
    ProVerif,
    Unit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Comment,
    Text,
    Word,
    Mark,
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
    pub line: u32,
}

impl Token {
    pub fn bytes<'a>(&self, source: &'a [u8]) -> &'a [u8] {
        source.get(self.start..self.end).unwrap_or_default()
    }
}

const DEEPEST: u32 = 64;

type Lexed = Result<(), u32>;

pub fn language(path: &str, first_line: &[u8]) -> Option<Language> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let Some((_, extension)) = name.rsplit_once('.') else {
        let shell = first_line.starts_with(b"#!")
            && first_line
                .split(|byte| b"/ \t".contains(byte))
                .any(|word| matches!(word, b"sh" | b"bash"));
        return shell.then_some(Language::Shell);
    };
    Some(match extension {
        "rs" => Language::Rust,
        "cs" => Language::CSharp,
        "c" | "h" | "cc" | "cpp" | "hpp" => Language::C,
        "sh" => Language::Shell,
        "toml" => Language::Toml,
        "yml" | "yaml" => Language::Yaml,
        "spthy" => Language::Tamarin,
        "pv" | "pvl" | "cv" | "ocv" => Language::ProVerif,
        "service" | "socket" | "timer" | "conf" | "network" => Language::Unit,
        _ => return None,
    })
}

pub fn tokens(language: Language, source: &[u8]) -> Result<Vec<Token>, u32> {
    let mut scan = Scan {
        source,
        at: 0,
        line: 1,
        depth: 0,
        heredocs: Vec::new(),
        out: Vec::new(),
    };
    match language {
        Language::Rust => scan.rust()?,
        Language::CSharp => scan.csharp(false)?,
        Language::C => scan.c()?,
        Language::Shell => scan.shell(None)?,
        Language::Toml => scan.toml()?,
        Language::Yaml => scan.yaml()?,
        Language::Tamarin => scan.tamarin()?,
        Language::ProVerif => scan.proverif()?,
        Language::Unit => scan.unit(),
    }
    scan.out.sort_by_key(|token| token.start);
    Ok(scan.out)
}

struct Scan<'a> {
    source: &'a [u8],
    at: usize,
    line: u32,
    depth: u32,
    heredocs: Vec<(Vec<u8>, bool)>,
    out: Vec<Token>,
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80
}

fn is_blank(byte: u8) -> bool {
    byte.is_ascii_whitespace() || byte == 0x0b
}

impl Scan<'_> {
    fn peek(&self, ahead: usize) -> Option<u8> {
        self.source.get(self.at + ahead).copied()
    }

    fn done(&self) -> bool {
        self.at >= self.source.len()
    }

    fn step(&mut self) {
        if let Some(byte) = self.peek(0) {
            self.at += 1;
            if byte == b'\n' {
                self.line += 1;
            }
        }
    }

    fn skip(&mut self, count: usize) {
        for _ in 0..count {
            self.step();
        }
    }

    fn looking(&self, text: &[u8]) -> bool {
        self.source
            .get(self.at..)
            .is_some_and(|rest| rest.starts_with(text))
    }

    fn run_of(&self, byte: u8, from: usize) -> usize {
        let mut count = 0;
        while self.peek(from + count) == Some(byte) {
            count += 1;
        }
        count
    }

    fn here(&self) -> (usize, u32) {
        (self.at, self.line)
    }

    fn push(&mut self, kind: Kind, (start, line): (usize, u32)) {
        self.out.push(Token {
            kind,
            start,
            end: self.at,
            line,
        });
    }

    fn mark(&mut self) {
        let here = self.here();
        self.step();
        self.push(Kind::Mark, here);
    }

    fn word(&mut self) -> &[u8] {
        let start = self.at;
        while self.peek(0).is_some_and(is_word) {
            self.step();
        }
        self.source.get(start..self.at).unwrap_or_default()
    }

    fn through(&mut self, close: &[u8], line: u32) -> Lexed {
        while !self.looking(close) {
            if self.done() {
                return Err(line);
            }
            self.step();
        }
        self.skip(close.len());
        Ok(())
    }

    fn rest_of_line(&mut self, continued: bool) {
        while let Some(byte) = self.peek(0) {
            if continued && (self.looking(b"\\\n") || self.looking(b"\\\r\n")) {
                self.step();
                self.skip(self.run_of(b'\r', 0) + 1);
            } else if byte == b'\n' {
                return;
            } else {
                self.step();
            }
        }
    }

    fn quoted(&mut self, quote: u8, many_lines: bool) -> Lexed {
        let line = self.line;
        self.step();
        loop {
            match self.peek(0) {
                None => return Err(line),
                Some(b'\n') if !many_lines => return Err(line),
                Some(b'\\') => self.skip(2),
                Some(byte) => {
                    self.step();
                    if byte == quote {
                        return Ok(());
                    }
                }
            }
        }
    }

    fn text(&mut self, quote: u8, many_lines: bool) -> Lexed {
        let here = self.here();
        self.quoted(quote, many_lines)?;
        self.push(Kind::Text, here);
        Ok(())
    }

    fn block(&mut self, open: &[u8], close: &[u8], nested: bool) -> Lexed {
        let here = self.here();
        let mut depth = 1;
        self.skip(open.len());
        while depth > 0 {
            if self.done() {
                return Err(here.1);
            }
            if self.looking(close) {
                self.skip(close.len());
                depth -= 1;
            } else if nested && self.looking(open) {
                self.skip(open.len());
                depth += 1;
            } else {
                self.step();
            }
        }
        self.push(Kind::Comment, here);
        Ok(())
    }

    fn line_comment(&mut self, continued: bool) {
        let here = self.here();
        self.rest_of_line(continued);
        self.push(Kind::Comment, here);
    }

    fn trivia(&mut self, nested: bool, continued: bool) -> Result<bool, u32> {
        if self.peek(0).is_some_and(is_blank) {
            self.step();
        } else if self.looking(b"//") {
            self.line_comment(continued);
        } else if self.looking(b"/*") {
            self.block(b"/*", b"*/", nested)?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    fn deeper(&mut self, inner: impl FnOnce(&mut Self) -> Lexed) -> Lexed {
        if self.depth >= DEEPEST {
            return Err(self.line);
        }
        self.depth += 1;
        let result = inner(self);
        self.depth -= 1;
        result
    }

    fn rust(&mut self) -> Lexed {
        if self.looking(b"#!") {
            let after = self.source.iter().skip(2).find(|byte| !is_blank(**byte));
            if after != Some(&b'[') {
                self.rest_of_line(false);
            }
        }
        while let Some(byte) = self.peek(0) {
            if self.trivia(true, false)? {
                continue;
            }
            match byte {
                b'"' => self.text(b'"', true)?,
                b'\'' => self.rust_quote()?,
                _ if is_word(byte) => self.rust_word()?,
                _ => self.mark(),
            }
        }
        Ok(())
    }

    fn rust_quote(&mut self) -> Lexed {
        let width = match self.peek(1) {
            Some(b'\\') => return self.text(b'\'', false),
            Some(0xf0..) => 4,
            Some(0xe0..) => 3,
            Some(0xc0..) => 2,
            _ => 1,
        };
        if self.peek(1 + width) == Some(b'\'') {
            let here = self.here();
            self.skip(width + 2);
            self.push(Kind::Text, here);
        } else {
            self.mark();
        }
        Ok(())
    }

    fn rust_word(&mut self) -> Lexed {
        let here = self.here();
        let word = self.word().to_vec();
        let hashes = self.run_of(b'#', 0);
        let next = self.peek(hashes);
        match word.as_slice() {
            b"r" | b"br" | b"cr" if next == Some(b'"') => {
                let mut close = vec![b'"'];
                close.resize(hashes + 1, b'#');
                self.skip(hashes + 1);
                self.through(&close, here.1)?;
                self.push(Kind::Text, here);
            }
            b"r" if hashes == 1 && next.is_some_and(is_word) => {
                self.step();
                self.word();
                self.push(Kind::Word, here);
            }
            b"b" | b"c" if self.peek(0) == Some(b'"') => {
                self.quoted(b'"', true)?;
                self.push(Kind::Text, here);
            }
            b"b" if self.peek(0) == Some(b'\'') => {
                self.quoted(b'\'', false)?;
                self.push(Kind::Text, here);
            }
            _ => self.push(Kind::Word, here),
        }
        Ok(())
    }

    fn csharp(&mut self, hole: bool) -> Lexed {
        let opened = self.line;
        let mut braces = 0u32;
        while let Some(byte) = self.peek(0) {
            if self.trivia(false, false)? {
                continue;
            }
            match byte {
                b'}' if hole && braces == 0 => return Ok(()),
                b'}' => {
                    braces = braces.saturating_sub(1);
                    self.mark();
                }
                b'{' => {
                    braces += 1;
                    self.mark();
                }
                b'\'' => self.text(b'\'', false)?,
                b'"' | b'$' | b'@' => self.csharp_string()?,
                b'#' => self.directive(&[b"region", b"endregion", b"error", b"warning"]),
                _ if is_word(byte) => {
                    let here = self.here();
                    self.word();
                    self.push(Kind::Word, here);
                }
                _ => self.mark(),
            }
        }
        if hole { Err(opened) } else { Ok(()) }
    }

    fn directive(&mut self, free_text: &[&[u8]]) {
        self.mark();
        while matches!(self.peek(0), Some(b' ' | b'\t')) {
            self.step();
        }
        let here = self.here();
        let word = self.word().to_vec();
        if free_text.contains(&word.as_slice()) {
            while !matches!(self.peek(0), None | Some(b'\n')) && !self.looking(b"//") {
                self.step();
            }
        }
        if self.at > here.0 {
            self.push(Kind::Word, here);
        }
    }

    fn csharp_string(&mut self) -> Lexed {
        let here = self.here();
        let mut dollars = 0;
        let mut verbatim = false;
        let mut prefix = 0;
        loop {
            match self.peek(prefix) {
                Some(b'$') => dollars += 1,
                Some(b'@') => verbatim = true,
                Some(b'"') => break,
                _ => {
                    self.mark();
                    return Ok(());
                }
            }
            prefix += 1;
        }
        self.skip(prefix);
        let quotes = self.run_of(b'"', 0);
        if !verbatim && quotes >= 3 {
            self.csharp_raw(quotes, dollars)?;
        } else {
            self.csharp_plain(verbatim, dollars > 0)?;
        }
        self.push(Kind::Text, here);
        Ok(())
    }

    fn csharp_raw(&mut self, quotes: usize, dollars: usize) -> Lexed {
        let line = self.line;
        self.skip(quotes);
        loop {
            match self.peek(0) {
                None => return Err(line),
                Some(b'"') => {
                    let run = self.run_of(b'"', 0);
                    self.skip(run);
                    if run >= quotes {
                        return Ok(());
                    }
                }
                Some(b'{') if dollars > 0 => {
                    let run = self.run_of(b'{', 0);
                    self.skip(run);
                    if run >= dollars {
                        self.deeper(|scan| scan.csharp(true))?;
                        self.skip(dollars);
                    }
                }
                Some(_) => self.step(),
            }
        }
    }

    fn csharp_plain(&mut self, verbatim: bool, holes: bool) -> Lexed {
        let line = self.line;
        self.step();
        loop {
            match self.peek(0) {
                None => return Err(line),
                Some(b'"') if verbatim && self.peek(1) == Some(b'"') => self.skip(2),
                Some(b'"') => {
                    self.step();
                    return Ok(());
                }
                Some(b'\\') if !verbatim => self.skip(2),
                Some(b'\n') if !verbatim => return Err(line),
                Some(b'{') if holes && self.peek(1) == Some(b'{') => self.skip(2),
                Some(b'{') if holes => {
                    self.step();
                    self.deeper(|scan| scan.csharp(true))?;
                    self.step();
                }
                Some(_) => self.step(),
            }
        }
    }

    fn c(&mut self) -> Lexed {
        while let Some(byte) = self.peek(0) {
            if self.trivia(false, true)? {
                continue;
            }
            match byte {
                b'"' | b'\'' => self.text(byte, false)?,
                b'#' => self.directive(&[b"error", b"warning"]),
                _ if is_word(byte) => self.c_word()?,
                _ => self.mark(),
            }
        }
        Ok(())
    }

    fn c_word(&mut self) -> Lexed {
        let here = self.here();
        let word = self.word().to_vec();
        if matches!(word.as_slice(), b"R" | b"LR" | b"uR" | b"UR" | b"u8R")
            && self.peek(0) == Some(b'"')
        {
            self.step();
            let start = self.at;
            self.through(b"(", here.1)?;
            let tag = self.source.get(start..self.at - 1).unwrap_or_default();
            let close = [b")", tag, b"\""].concat();
            self.through(&close, here.1)?;
            self.push(Kind::Text, here);
            return Ok(());
        }
        if word.first().is_some_and(u8::is_ascii_digit) {
            while self.peek(0) == Some(b'\'') && self.peek(1).is_some_and(is_word) {
                self.step();
                self.word();
            }
        }
        self.push(Kind::Word, here);
        Ok(())
    }

    fn shell(&mut self, close: Option<u8>) -> Lexed {
        let opened = self.line;
        let mut fresh = true;
        let mut parens = 0u32;
        let mut cases = 0u32;
        while let Some(byte) = self.peek(0) {
            if close == Some(byte) && (byte == b'`' || (parens == 0 && cases == 0)) {
                self.step();
                return Ok(());
            }
            if self.looking(b"\\\n") {
                self.skip(2);
            } else if byte == b'\n' {
                self.step();
                self.heredoc_bodies()?;
                fresh = true;
            } else if is_blank(byte) {
                self.step();
                fresh = true;
            } else if byte == b'#' && fresh {
                self.shell_comment();
            } else if fresh && self.looking(b"((") {
                self.skip(2);
                self.arithmetic()?;
            } else if b";&|()<>".contains(&byte) {
                match byte {
                    b'(' => parens += 1,
                    b')' => parens = parens.saturating_sub(1),
                    _ => {}
                }
                self.shell_operator()?;
                fresh = true;
            } else if self.shell_quote()? {
                fresh = false;
            } else {
                let word = self.shell_word();
                match word.as_slice() {
                    b"case" if fresh => cases += 1,
                    b"esac" if fresh => cases = cases.saturating_sub(1),
                    _ => {}
                }
                fresh = false;
            }
        }
        if close.is_some() || !self.heredocs.is_empty() {
            return Err(opened);
        }
        Ok(())
    }

    fn shell_comment(&mut self) {
        if self.at == 0 && self.looking(b"#!") {
            self.rest_of_line(false);
        } else {
            self.line_comment(false);
        }
    }

    fn shell_word(&mut self) -> Vec<u8> {
        let here = self.here();
        self.step();
        while self
            .peek(0)
            .is_some_and(|byte| !is_blank(byte) && !b"'\"$`\\();&|<>".contains(&byte))
        {
            self.step();
        }
        self.push(Kind::Word, here);
        self.source
            .get(here.0..self.at)
            .unwrap_or_default()
            .to_vec()
    }

    fn shell_operator(&mut self) -> Lexed {
        if self.looking(b"<(") || self.looking(b">(") {
            self.skip(2);
            return self.deeper(|scan| scan.shell(Some(b')')));
        }
        if self.looking(b"<<<") {
            self.skip(3);
        } else if self.looking(b"<<") {
            self.skip(2);
            return self.heredoc_start();
        } else {
            self.mark();
        }
        Ok(())
    }

    fn heredoc_start(&mut self) -> Lexed {
        let line = self.line;
        let strip = self.peek(0) == Some(b'-');
        self.skip(usize::from(strip));
        while matches!(self.peek(0), Some(b' ' | b'\t')) {
            self.step();
        }
        let mut name = Vec::new();
        while let Some(byte) = self.peek(0) {
            if is_blank(byte) || b";&|()<>".contains(&byte) {
                break;
            }
            if !b"'\"\\".contains(&byte) {
                name.push(byte);
            }
            self.step();
        }
        if name.is_empty() {
            return Err(line);
        }
        self.heredocs.push((name, strip));
        Ok(())
    }

    fn heredoc_bodies(&mut self) -> Lexed {
        for (name, strip) in std::mem::take(&mut self.heredocs) {
            let here = self.here();
            loop {
                if self.done() {
                    return Err(here.1);
                }
                let start = self.at;
                self.rest_of_line(false);
                let mut line = self.source.get(start..self.at).unwrap_or_default();
                self.step();
                while strip && line.first() == Some(&b'\t') {
                    line = line.get(1..).unwrap_or_default();
                }
                if line == name {
                    break;
                }
            }
            self.push(Kind::Text, here);
        }
        Ok(())
    }

    fn shell_quote(&mut self) -> Result<bool, u32> {
        let here = self.here();
        match self.peek(0) {
            Some(b'\\') => self.skip(2),
            Some(b'\'') => {
                self.step();
                self.through(b"'", here.1)?;
            }
            Some(b'"') => self.double_quotes()?,
            Some(b'`') => {
                self.step();
                self.deeper(|scan| scan.shell(Some(b'`')))?;
            }
            Some(b'$') => self.dollar(false)?,
            _ => return Ok(false),
        }
        self.push(Kind::Text, here);
        Ok(true)
    }

    fn double_quotes(&mut self) -> Lexed {
        let line = self.line;
        self.step();
        loop {
            match self.peek(0) {
                None => return Err(line),
                Some(b'"') => {
                    self.step();
                    return Ok(());
                }
                Some(b'\\') => self.skip(2),
                Some(b'`') => {
                    self.step();
                    self.deeper(|scan| scan.shell(Some(b'`')))?;
                }
                Some(b'$') => self.dollar(true)?,
                Some(_) => self.step(),
            }
        }
    }

    fn dollar(&mut self, inside_quotes: bool) -> Lexed {
        match self.peek(1) {
            Some(b'\'') if !inside_quotes => {
                self.step();
                self.quoted(b'\'', true)
            }
            Some(b'"') if !inside_quotes => {
                self.step();
                self.double_quotes()
            }
            Some(b'(') if self.peek(2) == Some(b'(') => {
                self.skip(3);
                self.arithmetic()
            }
            Some(b'(') => {
                self.skip(2);
                self.deeper(|scan| scan.shell(Some(b')')))
            }
            Some(b'{') => {
                self.skip(2);
                self.deeper(|scan| scan.parameter(inside_quotes))
            }
            Some(b'#') => {
                self.skip(2);
                Ok(())
            }
            _ => {
                self.step();
                Ok(())
            }
        }
    }

    fn arithmetic(&mut self) -> Lexed {
        let line = self.line;
        let mut parens = 2u32;
        while parens > 0 {
            match self.peek(0) {
                None => return Err(line),
                Some(b'$') => self.dollar(false)?,
                Some(b'"') => self.double_quotes()?,
                Some(byte) => {
                    match byte {
                        b'(' => parens += 1,
                        b')' => parens -= 1,
                        _ => {}
                    }
                    self.step();
                }
            }
        }
        Ok(())
    }

    fn parameter(&mut self, inside_quotes: bool) -> Lexed {
        let line = self.line;
        loop {
            match self.peek(0) {
                None => return Err(line),
                Some(b'}') => {
                    self.step();
                    return Ok(());
                }
                Some(b'\'') if inside_quotes => self.step(),
                Some(_) => {
                    if !self.shell_quote()? {
                        self.step();
                    }
                }
            }
        }
    }

    fn toml(&mut self) -> Lexed {
        while let Some(byte) = self.peek(0) {
            let here = self.here();
            if is_blank(byte) {
                self.step();
            } else if byte == b'#' {
                self.line_comment(false);
            } else if self.looking(b"\"\"\"") || self.looking(b"'''") {
                self.toml_block(byte)?;
                self.push(Kind::Text, here);
            } else if byte == b'"' {
                self.text(b'"', false)?;
            } else if byte == b'\'' {
                self.literal(false)?;
                self.push(Kind::Text, here);
            } else {
                self.mark();
            }
        }
        Ok(())
    }

    fn toml_block(&mut self, quote: u8) -> Lexed {
        let line = self.line;
        self.skip(3);
        loop {
            match self.peek(0) {
                None => return Err(line),
                Some(b'\\') if quote == b'"' => self.skip(2),
                Some(byte) if byte == quote => {
                    let run = self.run_of(quote, 0);
                    self.skip(run);
                    if run >= 3 {
                        return Ok(());
                    }
                }
                Some(_) => self.step(),
            }
        }
    }

    fn literal(&mut self, many_lines: bool) -> Lexed {
        let line = self.line;
        self.step();
        loop {
            match self.peek(0) {
                None => return Err(line),
                Some(b'\n') if !many_lines => return Err(line),
                Some(b'\'') => {
                    self.step();
                    if !(many_lines && self.peek(0) == Some(b'\'')) {
                        return Ok(());
                    }
                    self.step();
                }
                Some(_) => self.step(),
            }
        }
    }

    fn yaml(&mut self) -> Lexed {
        while !self.done() {
            let indent = self.run_of(b' ', 0);
            if self.yaml_line()? {
                self.yaml_block(indent);
            }
        }
        Ok(())
    }

    fn yaml_line(&mut self) -> Result<bool, u32> {
        let mut fresh = true;
        let mut opens_quote = true;
        let mut header = false;
        while let Some(byte) = self.peek(0) {
            let here = self.here();
            match byte {
                b'\n' => {
                    self.step();
                    break;
                }
                _ if is_blank(byte) => {
                    self.step();
                    fresh = true;
                    opens_quote = true;
                    continue;
                }
                b'#' if fresh => {
                    self.line_comment(false);
                    continue;
                }
                b'"' if opens_quote => self.text(b'"', true)?,
                b'\'' if opens_quote => {
                    self.literal(true)?;
                    self.push(Kind::Text, here);
                }
                b'|' | b'>' if fresh => header = self.yaml_header(),
                _ => self.mark(),
            }
            fresh = false;
            opens_quote = b"[{,:".contains(&byte);
        }
        Ok(header)
    }

    fn yaml_header(&mut self) -> bool {
        self.mark();
        while self
            .peek(0)
            .is_some_and(|byte| byte.is_ascii_digit() || b"+-".contains(&byte))
        {
            self.step();
        }
        let rest = self.source.get(self.at..).unwrap_or_default();
        let blank = rest
            .iter()
            .take_while(|byte| b" \t\r".contains(byte))
            .count();
        match rest.get(blank) {
            None | Some(b'\n') => true,
            Some(b'#') => blank > 0,
            Some(_) => false,
        }
    }

    fn yaml_block(&mut self, parent: usize) {
        let mut inside = None;
        let here = self.here();
        while !self.done() {
            let indent = self.run_of(b' ', 0);
            let blank = matches!(self.peek(indent), None | Some(b'\n' | b'\r'));
            if !blank && indent < *inside.get_or_insert(indent.max(parent + 1)) {
                break;
            }
            self.rest_of_line(false);
            self.step();
        }
        if self.at > here.0 {
            self.push(Kind::Text, here);
        }
    }

    fn unit(&mut self) {
        while let Some(byte) = self.peek(0) {
            if is_blank(byte) {
                self.step();
            } else if b"#;".contains(&byte) {
                self.line_comment(false);
            } else {
                let here = self.here();
                self.rest_of_line(false);
                self.push(Kind::Text, here);
            }
        }
    }

    fn tamarin(&mut self) -> Lexed {
        while let Some(byte) = self.peek(0) {
            if self.trivia(true, false)? {
                continue;
            }
            match byte {
                b'{' if self.peek(1) == Some(b'*') => self.block(b"{*", b"*}", false)?,
                b'\'' => self.text(b'\'', false)?,
                _ => self.mark(),
            }
        }
        Ok(())
    }

    fn proverif(&mut self) -> Lexed {
        while let Some(byte) = self.peek(0) {
            if is_blank(byte) {
                self.step();
            } else if self.looking(b"(*") {
                self.block(b"(*", b"*)", true)?;
            } else if byte == b'"' {
                self.text(b'"', true)?;
            } else {
                self.mark();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comments(language: Language, source: &str) -> Result<Vec<u32>, u32> {
        let found = tokens(language, source.as_bytes())?;
        Ok(found
            .iter()
            .filter(|token| token.kind == Kind::Comment)
            .map(|token| token.line)
            .collect())
    }

    fn check(language: Language, cases: &[(&str, Result<&[u32], u32>)]) {
        for (source, expected) in cases {
            let expected = expected.map(<[u32]>::to_vec);
            assert_eq!(
                comments(language, source),
                expected,
                "{language:?} {source}"
            );
        }
    }

    #[test]
    fn rust() {
        check(
            Language::Rust,
            &[
                ("let a = 1; // x\n", Ok(&[1])),
                ("/// x\nfn a() {}\n//! y", Ok(&[1, 3])),
                ("/* a /* b */ c */ fn a() {} /* d */", Ok(&[1, 1])),
                ("let a = \"// no\"; let b = \"\\\"// no\";", Ok(&[])),
                (
                    "let a = r#\"\"// no\"#; let r = br##\"\"# // no\"##;",
                    Ok(&[]),
                ),
                ("let a = '\"'; let b = '\\''; // x", Ok(&[1])),
                ("let a = b'\"'; let b = b\"//\"; let c = c\"//\";", Ok(&[])),
                ("fn a<'a>(b: &'a str) -> &'static str { b } // x", Ok(&[1])),
                ("let a = '\u{e9}'; let b = '\u{1f600}'; // x", Ok(&[1])),
                ("let r#fn = 1; // x", Ok(&[1])),
                ("#!/usr/bin/env run\nfn a() {} // x", Ok(&[2])),
                ("#![allow(x)] // x", Ok(&[1])),
                ("let a = \"open", Err(1)),
                ("\n/* open", Err(2)),
                ("let a = r#\"open\"", Err(1)),
                ("let a = 1 / 2 / 3;", Ok(&[])),
            ],
        );
    }

    #[test]
    fn csharp() {
        check(
            Language::CSharp,
            &[
                ("int a; // x\n/* y */", Ok(&[1, 2])),
                ("var a = \"// no\"; var b = @\"c:\\\"; // x", Ok(&[1])),
                ("var a = @\"a\"\"// no\"; // x", Ok(&[1])),
                ("var a = $\"{b} // no {{ {c[\"// no\"]}\"; // x", Ok(&[1])),
                ("var a = $\"{b /* x */}\";", Ok(&[1])),
                ("var a = $@\"{b}\"\" // no\";", Ok(&[])),
                ("var a = \"\"\"\n\" // no \"\"\n\"\"\"; // x", Ok(&[3])),
                ("var a = $$\"\"\"{ {{b}} // no\"\"\"; // x", Ok(&[1])),
                ("var a = \"\"; // x", Ok(&[1])),
                ("char a = '\"'; char b = '\\''; // x", Ok(&[1])),
                ("#region it's\n#endregion\nint @class; // x", Ok(&[3])),
                ("var a = \"open\n", Err(1)),
                ("var a = $\"{open", Err(1)),
            ],
        );
    }

    #[test]
    fn c() {
        check(
            Language::C,
            &[
                ("int a; // x \\\n still\nint b;", Ok(&[1])),
                ("int a; // x\nint b; /* y */", Ok(&[1, 2])),
                ("char *a = \"// no\"; char b = '\"'; // x", Ok(&[1])),
                ("auto a = R\"t()\" // no)t\"; // x", Ok(&[1])),
                ("int a = 1'000'000; // x", Ok(&[1])),
                ("#error don't\nint a; // x", Ok(&[2])),
                ("#include <a/b.h>\n", Ok(&[])),
                ("char *a = \"open\n\";", Err(1)),
                ("/* /* */ int a;", Ok(&[1])),
            ],
        );
    }

    #[test]
    fn shell() {
        check(
            Language::Shell,
            &[
                ("#!/usr/bin/bash\necho # x\n", Ok(&[2])),
                ("\n#!/usr/bin/bash\n", Ok(&[2])),
                (
                    "(($#)) || echo ${#name[@]} a#b ${v#prefix} ${v##*/}\n",
                    Ok(&[]),
                ),
                (
                    "echo $# '# no' \"# no $(echo '#' \"#\") `echo a#`\"\n",
                    Ok(&[]),
                ),
                ("echo \"$(date # x\n)\"\n", Ok(&[1])),
                ("echo $'it\\'s # no' \\# no\n", Ok(&[])),
                ("cat <<'E' <<-F\n# no '\nE\n# no\n\tF\n# x\n", Ok(&[6])),
                ("cat <<E\n# no\n", Err(2)),
                ("a=$((16#ff + ${#b}))\n((a << 2)) # x\n", Ok(&[2])),
                ("case $a in\n  '#') b ;; # x\n  c) d ;;\nesac\n", Ok(&[2])),
                ("a=$(case $b in c) d ;; esac) # x\n", Ok(&[1])),
                ("echo a;# x\n", Ok(&[1])),
                ("echo \"${a:-it's}\" # x\n", Ok(&[1])),
                ("cat <<<\"# no\" # x\n", Ok(&[1])),
                ("echo 'open\n", Err(1)),
                ("echo \"$(open\n", Err(1)),
            ],
        );
    }

    #[test]
    fn data_files() {
        check(
            Language::Toml,
            &[
                ("# x\na = 1 # y\n", Ok(&[1, 2])),
                ("a = \"# no\"\nb = '# no\\'\nc = \"\" # x\n", Ok(&[3])),
                (
                    "a = \"\"\"\n# no \"\" \\\"\"\"\"\"\nb = '''\n# no''' # x\n",
                    Ok(&[4]),
                ),
                ("a = \"open\n", Err(1)),
            ],
        );
        check(
            Language::Yaml,
            &[
                ("# x\na: b#c # y\n", Ok(&[1, 2])),
                ("a: '# no '' # no'\nb: \"# no\"\nc: it's # x\n", Ok(&[3])),
                ("a: |\n  # no\n\n  # no\nb: c # x\n", Ok(&[5])),
                ("- a: >-\n    # no\n  b: c # x\n", Ok(&[3])),
                ("a: [{b: '# no'}] # x\n", Ok(&[1])),
                ("a: b | c # x\n", Ok(&[1])),
                ("a: 'open", Err(1)),
            ],
        );
        check(
            Language::Unit,
            &[("[Unit]\n# x\n ; y\nExecStart=/a #no\n", Ok(&[2, 3]))],
        );
    }

    #[test]
    fn model_files() {
        check(
            Language::Tamarin,
            &[
                ("theory A // x\n/* a /* b */ c */ '//'\n", Ok(&[1, 2])),
                ("text{* x *}\nlemma a: \"All #i. A() @ i\"", Ok(&[1])),
                ("/* open", Err(1)),
            ],
        );
        check(
            Language::ProVerif,
            &[
                ("(* a (* b *) c *)\nlet x' = \"(* no *)\".", Ok(&[1])),
                ("free c: channel.\n(* open", Err(2)),
            ],
        );
    }

    #[test]
    fn languages() {
        assert_eq!(language("a/b.rs", b""), Some(Language::Rust));
        assert_eq!(
            language("scripts/xc", b"#!/usr/bin/bash"),
            Some(Language::Shell)
        );
        assert_eq!(
            language("a/run", b"#!/usr/bin/env sh"),
            Some(Language::Shell)
        );
        assert_eq!(language("a/run", b"#!/usr/bin/awk"), None);
        assert_eq!(language("a.d/run", b"text"), None);
        assert_eq!(language("a/b.md", b""), None);
    }

    #[test]
    fn deep_nesting_is_an_error_and_not_a_crash() {
        let source = "$(".repeat(100_000);
        assert_eq!(comments(Language::Shell, &source), Err(1));
        let source = "$\"{".repeat(100_000);
        assert_eq!(comments(Language::CSharp, &source), Err(1));
    }
}
