use crate::diag::{DResult, Diag};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Int(i64),
    Text(Vec<TextPart>),
    Ident(String),
    // keywords
    Fn, Let, Mut, If, Else, Match, Type, Test, Needs, Move, Clone, While, Return, True, False,
    // punctuation
    LParen, RParen, LBrace, RBrace, LBracket, RBracket, Comma, Semi, Colon, Arrow, FatArrow,
    Pipe, Plus, Minus, Star, Slash, Percent, Eq, EqEq, NotEq, Lt, LtEq, Gt, GtEq, AndAnd, OrOr, Bang,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TextPart {
    Lit(String),
    Interp(String), // source inside ${...}, parsed later as expression
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
    pub col: usize,
}

pub fn lex(src: &str) -> DResult<Vec<Token>> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut out = Vec::new();
    let peek = |chars: &Vec<char>, i: usize| chars.get(i).copied().unwrap_or('\0');
    while i < chars.len() {
        let c = chars[i];
        let (l, cc) = (line, col);
        macro_rules! adv {
            () => {{
                if chars[i] == '\n' { line += 1; col = 1; } else { col += 1; }
                i += 1;
            }};
        }
        match c {
            ' ' | '\t' | '\r' | '\n' => adv!(),
            '/' if peek(&chars, i + 1) == '/' => {
                while i < chars.len() && chars[i] != '\n' { adv!(); }
            }
            '0'..='9' => {
                let mut s = String::new();
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                    if chars[i] != '_' { s.push(chars[i]); }
                    adv!();
                }
                let v: i64 = s.parse().map_err(|_| Diag::new("E-LEX", format!("integer literal `{}` is out of range", s), l, cc))?;
                out.push(Token { tok: Tok::Int(v), line: l, col: cc });
            }
            '"' => {
                adv!();
                let mut parts: Vec<TextPart> = Vec::new();
                let mut lit = String::new();
                loop {
                    if i >= chars.len() {
                        return Err(Diag::new("E-LEX", "unterminated text literal", l, cc)
                            .suggest("close the text with a double quote"));
                    }
                    match chars[i] {
                        '"' => { adv!(); break; }
                        '\\' => {
                            adv!();
                            match peek(&chars, i) {
                                'n' => lit.push('\n'),
                                't' => lit.push('\t'),
                                '"' => lit.push('"'),
                                '\\' => lit.push('\\'),
                                '$' => lit.push('$'),
                                other => lit.push(other),
                            }
                            adv!();
                        }
                        '$' if peek(&chars, i + 1) == '{' => {
                            if !lit.is_empty() { parts.push(TextPart::Lit(std::mem::take(&mut lit))); }
                            adv!(); adv!();
                            let mut depth = 1;
                            let mut inner = String::new();
                            while i < chars.len() && depth > 0 {
                                match chars[i] {
                                    '{' => { depth += 1; inner.push(chars[i]); adv!(); }
                                    '}' => {
                                        depth -= 1;
                                        if depth > 0 { inner.push(chars[i]); }
                                        adv!();
                                    }
                                    _ => { inner.push(chars[i]); adv!(); }
                                }
                            }
                            if depth != 0 {
                                return Err(Diag::new("E-LEX", "unterminated ${...} interpolation", l, cc));
                            }
                            parts.push(TextPart::Interp(inner));
                        }
                        _ => { lit.push(chars[i]); adv!(); }
                    }
                }
                if !lit.is_empty() || parts.is_empty() { parts.push(TextPart::Lit(lit)); }
                out.push(Token { tok: Tok::Text(parts), line: l, col: cc });
            }
            'a'..='z' | 'A'..='Z' | '_' => {
                let mut s = String::new();
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    s.push(chars[i]);
                    adv!();
                }
                let tok = match s.as_str() {
                    "fn" => Tok::Fn, "let" => Tok::Let, "mut" => Tok::Mut, "if" => Tok::If,
                    "else" => Tok::Else, "match" => Tok::Match, "type" => Tok::Type,
                    "test" => Tok::Test, "needs" => Tok::Needs, "move" => Tok::Move,
                    "clone" => Tok::Clone, "while" => Tok::While, "return" => Tok::Return,
                    "true" => Tok::True, "false" => Tok::False,
                    _ => Tok::Ident(s),
                };
                out.push(Token { tok, line: l, col: cc });
            }
            '(' => { adv!(); out.push(Token { tok: Tok::LParen, line: l, col: cc }); }
            ')' => { adv!(); out.push(Token { tok: Tok::RParen, line: l, col: cc }); }
            '{' => { adv!(); out.push(Token { tok: Tok::LBrace, line: l, col: cc }); }
            '}' => { adv!(); out.push(Token { tok: Tok::RBrace, line: l, col: cc }); }
            '[' => { adv!(); out.push(Token { tok: Tok::LBracket, line: l, col: cc }); }
            ']' => { adv!(); out.push(Token { tok: Tok::RBracket, line: l, col: cc }); }
            ',' => { adv!(); out.push(Token { tok: Tok::Comma, line: l, col: cc }); }
            ';' => { adv!(); out.push(Token { tok: Tok::Semi, line: l, col: cc }); }
            ':' => { adv!(); out.push(Token { tok: Tok::Colon, line: l, col: cc }); }
            '+' => { adv!(); out.push(Token { tok: Tok::Plus, line: l, col: cc }); }
            '*' => { adv!(); out.push(Token { tok: Tok::Star, line: l, col: cc }); }
            '/' => { adv!(); out.push(Token { tok: Tok::Slash, line: l, col: cc }); }
            '%' => { adv!(); out.push(Token { tok: Tok::Percent, line: l, col: cc }); }
            '-' => {
                if peek(&chars, i + 1) == '>' { adv!(); adv!(); out.push(Token { tok: Tok::Arrow, line: l, col: cc }); }
                else { adv!(); out.push(Token { tok: Tok::Minus, line: l, col: cc }); }
            }
            '=' => {
                if peek(&chars, i + 1) == '=' { adv!(); adv!(); out.push(Token { tok: Tok::EqEq, line: l, col: cc }); }
                else if peek(&chars, i + 1) == '>' { adv!(); adv!(); out.push(Token { tok: Tok::FatArrow, line: l, col: cc }); }
                else { adv!(); out.push(Token { tok: Tok::Eq, line: l, col: cc }); }
            }
            '!' => {
                if peek(&chars, i + 1) == '=' { adv!(); adv!(); out.push(Token { tok: Tok::NotEq, line: l, col: cc }); }
                else { adv!(); out.push(Token { tok: Tok::Bang, line: l, col: cc }); }
            }
            '<' => {
                if peek(&chars, i + 1) == '=' { adv!(); adv!(); out.push(Token { tok: Tok::LtEq, line: l, col: cc }); }
                else { adv!(); out.push(Token { tok: Tok::Lt, line: l, col: cc }); }
            }
            '>' => {
                if peek(&chars, i + 1) == '=' { adv!(); adv!(); out.push(Token { tok: Tok::GtEq, line: l, col: cc }); }
                else { adv!(); out.push(Token { tok: Tok::Gt, line: l, col: cc }); }
            }
            '&' if peek(&chars, i + 1) == '&' => { adv!(); adv!(); out.push(Token { tok: Tok::AndAnd, line: l, col: cc }); }
            '|' => {
                if peek(&chars, i + 1) == '|' { adv!(); adv!(); out.push(Token { tok: Tok::OrOr, line: l, col: cc }); }
                else { adv!(); out.push(Token { tok: Tok::Pipe, line: l, col: cc }); }
            }
            other => {
                return Err(Diag::new("E-LEX", format!("unexpected character `{}`", other), l, cc)
                    .suggest("remove it, or check for a typo"));
            }
        }
    }
    out.push(Token { tok: Tok::Eof, line, col });
    Ok(out)
}
