//! Agent-friendly diagnostics: stable error codes, exact span, source
//! excerpt with caret, and a concrete suggested fix. `--json` emits the
//! same data machine-readably so coding agents can act on it directly.

#[derive(Debug, Clone)]
pub struct Diag {
    pub code: &'static str,
    pub message: String,
    pub line: usize, // 1-based
    pub col: usize,  // 1-based
    pub suggestion: Option<String>,
}

impl Diag {
    pub fn new(code: &'static str, message: impl Into<String>, line: usize, col: usize) -> Self {
        Diag { code, message: message.into(), line, col, suggestion: None }
    }
    pub fn suggest(mut self, s: impl Into<String>) -> Self {
        self.suggestion = Some(s.into());
        self
    }
    pub fn render(&self, source: &str, file: &str) -> String {
        let mut out = format!("error[{}]: {}\n  --> {}:{}:{}\n", self.code, self.message, file, self.line, self.col);
        if let Some(src_line) = source.lines().nth(self.line.saturating_sub(1)) {
            out.push_str(&format!("   |\n{:>3} | {}\n   | {}^\n", self.line, src_line, " ".repeat(self.col.saturating_sub(1))));
        }
        if let Some(s) = &self.suggestion {
            out.push_str(&format!("   = help: {}\n", s));
        }
        out
    }
    pub fn to_json(&self, file: &str) -> String {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        format!(
            "{{\"code\":\"{}\",\"message\":\"{}\",\"file\":\"{}\",\"line\":{},\"col\":{},\"suggestion\":{}}}",
            self.code,
            esc(&self.message),
            esc(file),
            self.line,
            self.col,
            match &self.suggestion {
                Some(s) => format!("\"{}\"", esc(s)),
                None => "null".to_string(),
            }
        )
    }
}

pub type DResult<T> = Result<T, Diag>;

/// Levenshtein distance for "did you mean" suggestions.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i];
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur.push((prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost));
        }
        prev = cur;
    }
    prev[b.len()]
}

pub fn did_you_mean<'a>(name: &str, candidates: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut best: Option<(usize, &str)> = None;
    for c in candidates {
        let d = edit_distance(name, c);
        if d <= 2 && best.map_or(true, |(bd, _)| d < bd) {
            best = Some((d, c));
        }
    }
    best.map(|(_, c)| c.to_string())
}
