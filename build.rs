//! Generates the WGSL constants from `src/geometry.rs` (TODO Phase 2: one
//! source of truth for the frame geometry).
//!
//! It reads every `pub const NAME: u32|f32 = <expr>;` in `src/geometry.rs`,
//! evaluates the expression (the file uses `WIDTH / CELL_W` style arithmetic),
//! and writes `$OUT_DIR/geometry.wgsl`:
//!
//! ```wgsl
//! const WIDTH: u32 = 1920u;
//! const COLS: u32 = 240u;
//! const PERIOD: f32 = 14.0;
//! ```
//!
//! Change a number in `geometry.rs` and both the Rust code and the shader
//! constants move together.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=src/geometry.rs");

    let src = fs::read_to_string("src/geometry.rs").expect("read src/geometry.rs");

    let mut env: HashMap<String, f64> = HashMap::new();
    let mut out = String::from("// generated from src/geometry.rs by build.rs — do not edit\n");

    for line in src.lines() {
        let line = line.split("//").next().unwrap_or("").trim();
        let rest = match line.strip_prefix("pub const ") {
            Some(r) => r,
            None => continue,
        };
        let (name, after) = match rest.split_once(':') {
            Some(x) => x,
            None => continue,
        };
        let (ty, expr) = match after.split_once('=') {
            Some(x) => x,
            None => continue,
        };
        let name = name.trim();
        let ty = ty.trim();
        let expr = expr.trim().trim_end_matches(';').trim();

        let value = eval(expr, &env).unwrap_or_else(|e| panic!("{name}: {e}"));
        env.insert(name.to_string(), value);

        match ty {
            "u32" => out.push_str(&format!("const {}: u32 = {}u;\n", name, value as u64)),
            "f32" => {
                let text = format!("{value}");
                let text = if text.contains('.') {
                    text
                } else {
                    format!("{text}.0")
                };
                out.push_str(&format!("const {}: f32 = {};\n", name, text));
            }
            _ => panic!("{name}: unsupported type {ty}"),
        }
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("geometry.wgsl"), out).expect("write geometry.wgsl");
}

/// A tiny arithmetic evaluator: numbers, names from `env`, `+ - * /` and
/// parentheses.
fn eval(expr: &str, env: &HashMap<String, f64>) -> Result<f64, String> {
    let bytes: Vec<u8> = expr.bytes().collect();
    let mut p = Parser {
        s: &bytes,
        i: 0,
        env,
    };
    let v = p.expr()?;
    p.skip();
    if p.i != p.s.len() {
        return Err(format!("trailing input in `{expr}`"));
    }
    Ok(v)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    env: &'a HashMap<String, f64>,
}

impl<'a> Parser<'a> {
    fn skip(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }

    fn expr(&mut self) -> Result<f64, String> {
        let mut v = self.term()?;
        loop {
            self.skip();
            match self.peek() {
                Some(b'+') => {
                    self.i += 1;
                    v += self.term()?;
                }
                Some(b'-') => {
                    self.i += 1;
                    v -= self.term()?;
                }
                _ => return Ok(v),
            }
        }
    }

    fn term(&mut self) -> Result<f64, String> {
        let mut v = self.factor()?;
        loop {
            self.skip();
            match self.peek() {
                Some(b'*') => {
                    self.i += 1;
                    v *= self.factor()?;
                }
                Some(b'/') => {
                    self.i += 1;
                    let d = self.factor()?;
                    if d == 0.0 {
                        return Err("division by zero".to_string());
                    }
                    v /= d;
                }
                _ => return Ok(v),
            }
        }
    }

    fn factor(&mut self) -> Result<f64, String> {
        self.skip();
        match self.peek() {
            Some(b'(') => {
                self.i += 1;
                let v = self.expr()?;
                self.skip();
                if self.peek() != Some(b')') {
                    return Err("missing )".to_string());
                }
                self.i += 1;
                Ok(v)
            }
            Some(b'-') => {
                self.i += 1;
                Ok(-self.factor()?)
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => {
                let start = self.i;
                while self.i < self.s.len()
                    && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.')
                {
                    self.i += 1;
                }
                let text = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("");
                text.parse::<f64>()
                    .map_err(|_| format!("bad number `{text}`"))
            }
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => {
                let start = self.i;
                while self.i < self.s.len()
                    && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_')
                {
                    self.i += 1;
                }
                let name = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("");
                self.env
                    .get(name)
                    .copied()
                    .ok_or_else(|| format!("unknown name `{name}`"))
            }
            _ => Err("expected a value".to_string()),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
}
