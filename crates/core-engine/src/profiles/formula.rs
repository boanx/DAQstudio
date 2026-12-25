use crate::profiles::ProfilePoint;
use std::f64::consts::{E, PI};

/// Maksimum sabit yığın (stack) bayt-kodu uzunluğu (sıfır heap tahsisatı için).
pub const MAX_FORMULA_OPS: usize = 128;
pub const MAX_STACK_DEPTH: usize = 32;

/// Matematiksel formülde türev alınan bağımsız değişken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndepVar {
    Time,
    Position,
    Force,
}

/// Formül değerlendirme değişkenleri.
#[derive(Debug, Clone, Copy, Default)]
pub struct FormulaVars {
    pub t: f64,
    pub x: f64,
    pub f: f64,
    pub cycle: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum VarId {
    T,
    X,
    F,
    Cycle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Func1 {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Abs,
    Sqrt,
    Exp,
    Ln,
    Log10,
    Step,
    Ramp,
    Tri,
    Sq,
    SCurve,
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum TernaryOp {
    Clamp,
    If,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum FormulaOp {
    PushConst(f64),
    PushVar(VarId),
    Unary(Func1),
    Binary(BinOp),
    Ternary(TernaryOp),
}

/// Sıfır heap tahsisatlı (`Copy`), sabit boyutlu stack-bytecode matematiksel eğri motoru.
/// 25 kHz döngüde her çevrimde nanonsaniyeler içinde güvenle çalışır.
#[derive(Debug, Clone, Copy)]
pub struct CompiledFormula {
    ops: [FormulaOp; MAX_FORMULA_OPS],
    len: usize,
}

impl Default for CompiledFormula {
    fn default() -> Self {
        Self::compile("0").unwrap()
    }
}

impl CompiledFormula {
    /// Matematiksel ifadeyi ayrıştırıp sabit boyutlu stack-bytecode VM'e derler.
    pub fn compile(expr: &str) -> Result<Self, String> {
        let tokens = tokenize(expr)?;
        if tokens.is_empty() {
            return Err("Formül boş olamaz.".into());
        }
        let mut compiler = Parser {
            tokens: &tokens,
            pos: 0,
            ops: [FormulaOp::PushConst(0.0); MAX_FORMULA_OPS],
            len: 0,
        };
        compiler.parse_comparison()?;
        if compiler.pos < compiler.tokens.len() {
            return Err(format!(
                "Beklenmeyen sembol: {:?}",
                compiler.tokens[compiler.pos]
            ));
        }
        Ok(Self {
            ops: compiler.ops,
            len: compiler.len,
        })
    }

    #[inline]
    pub fn op_count(&self) -> usize {
        self.len
    }

    /// Formülü `vars` değerleriyle sıfır tahsisatlı olarak değerlendirir (`NaN`/`Inf` -> `0.0`).
    #[inline]
    pub fn eval(&self, vars: FormulaVars) -> f64 {
        let mut stack = [0.0f64; MAX_STACK_DEPTH];
        let mut sp = 0usize;

        for i in 0..self.len {
            match self.ops[i] {
                FormulaOp::PushConst(v) => {
                    if sp >= MAX_STACK_DEPTH {
                        return 0.0;
                    }
                    stack[sp] = v;
                    sp += 1;
                }
                FormulaOp::PushVar(id) => {
                    if sp >= MAX_STACK_DEPTH {
                        return 0.0;
                    }
                    stack[sp] = match id {
                        VarId::T => vars.t,
                        VarId::X => vars.x,
                        VarId::F => vars.f,
                        VarId::Cycle => vars.cycle,
                    };
                    sp += 1;
                }
                FormulaOp::Unary(f) => {
                    if sp < 1 {
                        return 0.0;
                    }
                    let a = stack[sp - 1];
                    let r = match f {
                        Func1::Sin => a.sin(),
                        Func1::Cos => a.cos(),
                        Func1::Tan => a.tan(),
                        Func1::Asin => a.clamp(-1.0, 1.0).asin(),
                        Func1::Acos => a.clamp(-1.0, 1.0).acos(),
                        Func1::Atan => a.atan(),
                        Func1::Abs => a.abs(),
                        Func1::Sqrt => {
                            if a < 0.0 {
                                0.0
                            } else {
                                a.sqrt()
                            }
                        }
                        Func1::Exp => a.clamp(-50.0, 50.0).exp(),
                        Func1::Ln => {
                            if a <= 0.0 {
                                0.0
                            } else {
                                a.ln()
                            }
                        }
                        Func1::Log10 => {
                            if a <= 0.0 {
                                0.0
                            } else {
                                a.log10()
                            }
                        }
                        Func1::Step => {
                            if a >= 0.0 {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        Func1::Ramp => a.max(0.0),
                        Func1::Tri => {
                            let ph = a.rem_euclid(1.0);
                            if ph < 0.5 {
                                4.0 * ph - 1.0
                            } else {
                                3.0 - 4.0 * ph
                            }
                        }
                        Func1::Sq => {
                            if a.rem_euclid(1.0) < 0.5 {
                                1.0
                            } else {
                                -1.0
                            }
                        }
                        Func1::SCurve => {
                            let u = a.clamp(0.0, 1.0);
                            u * u * u * (u * (u * 6.0 - 15.0) + 10.0)
                        }
                        Func1::Neg => -a,
                        Func1::Not => {
                            if a == 0.0 {
                                1.0
                            } else {
                                0.0
                            }
                        }
                    };
                    stack[sp - 1] = sanitize(r);
                }
                FormulaOp::Binary(op) => {
                    if sp < 2 {
                        return 0.0;
                    }
                    let b = stack[sp - 1];
                    let a = stack[sp - 2];
                    sp -= 1;
                    let r = match op {
                        BinOp::Add => a + b,
                        BinOp::Sub => a - b,
                        BinOp::Mul => a * b,
                        BinOp::Div => {
                            if b.abs() < 1e-12 {
                                0.0
                            } else {
                                a / b
                            }
                        }
                        BinOp::Pow => a.powf(b),
                        BinOp::Lt => {
                            if a < b {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        BinOp::Le => {
                            if a <= b {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        BinOp::Gt => {
                            if a > b {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        BinOp::Ge => {
                            if a >= b {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        BinOp::Eq => {
                            if (a - b).abs() < 1e-9 {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        BinOp::Ne => {
                            if (a - b).abs() >= 1e-9 {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        BinOp::Min => a.min(b),
                        BinOp::Max => a.max(b),
                    };
                    stack[sp - 1] = sanitize(r);
                }
                FormulaOp::Ternary(op) => {
                    if sp < 3 {
                        return 0.0;
                    }
                    let c = stack[sp - 1];
                    let b = stack[sp - 2];
                    let a = stack[sp - 3];
                    sp -= 2;
                    let r = match op {
                        TernaryOp::Clamp => {
                            let lo = b.min(c);
                            let hi = b.max(c);
                            a.clamp(lo, hi)
                        }
                        TernaryOp::If => {
                            if a != 0.0 {
                                b
                            } else {
                                c
                            }
                        }
                    };
                    stack[sp - 1] = sanitize(r);
                }
            }
        }

        if sp == 1 {
            sanitize(stack[0])
        } else {
            0.0
        }
    }

    /// Merkezî sonlu farklarla sayısal 1. ve 2. türev hesaplar (Feed-Forward için).
    #[inline]
    pub fn eval_with_derivatives(&self, vars: FormulaVars, wrt: IndepVar) -> ProfilePoint {
        let h = 1e-4;
        let v0 = self.eval(vars);
        let mut vp = vars;
        let mut vm = vars;
        match wrt {
            IndepVar::Time => {
                vp.t += h;
                vm.t -= h;
            }
            IndepVar::Position => {
                vp.x += h;
                vm.x -= h;
            }
            IndepVar::Force => {
                vp.f += h;
                vm.f -= h;
            }
        }
        let f_plus = self.eval(vp);
        let f_minus = self.eval(vm);
        let vel = sanitize((f_plus - f_minus) / (2.0 * h));
        let acc = sanitize((f_plus - 2.0 * v0 + f_minus) / (h * h));
        ProfilePoint {
            value: v0,
            vel,
            acc,
            jerk: 0.0,
        }
    }
}

#[inline]
fn sanitize(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Bang,
    Lt,
    Le,
    Gt,
    Ge,
    EqEq,
    Ne,
    LParen,
    RParen,
    Comma,
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                i += 1;
                if i < chars.len() && (chars[i] == '+' || chars[i] == '-') {
                    i += 1;
                }
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let s: String = chars[start..i].iter().collect();
            let v = s
                .parse::<f64>()
                .map_err(|_| format!("Geçersiz sayı sabiti: '{s}'"))?;
            tokens.push(Token::Num(v));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            tokens.push(Token::Ident(ident.to_lowercase()));
            continue;
        }

        let next = chars.get(i + 1).copied();
        match (c, next) {
            ('+', _) => tokens.push(Token::Plus),
            ('-', _) => tokens.push(Token::Minus),
            ('*', _) => tokens.push(Token::Star),
            ('/', _) => tokens.push(Token::Slash),
            ('^', _) => tokens.push(Token::Caret),
            ('(', _) => tokens.push(Token::LParen),
            (')', _) => tokens.push(Token::RParen),
            (',', _) => tokens.push(Token::Comma),
            ('<', Some('=')) => {
                tokens.push(Token::Le);
                i += 1;
            }
            ('<', _) => tokens.push(Token::Lt),
            ('>', Some('=')) => {
                tokens.push(Token::Ge);
                i += 1;
            }
            ('>', _) => tokens.push(Token::Gt),
            ('=', Some('=')) => {
                tokens.push(Token::EqEq);
                i += 1;
            }
            ('!', Some('=')) => {
                tokens.push(Token::Ne);
                i += 1;
            }
            ('!', _) => tokens.push(Token::Bang),
            _ => return Err(format!("Tanınmayan karakter: '{c}'")),
        }
        i += 1;
    }

    Ok(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    ops: [FormulaOp; MAX_FORMULA_OPS],
    len: usize,
}

impl<'a> Parser<'a> {
    fn emit(&mut self, op: FormulaOp) -> Result<(), String> {
        if self.len >= MAX_FORMULA_OPS {
            return Err("Formül çok karmaşık (maksimum 128 işlem).".into());
        }
        self.ops[self.len] = op;
        self.len += 1;
        Ok(())
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<&Token> {
        let tok = self.tokens.get(self.pos);
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn expect(&mut self, expected: &Token) -> Result<(), String> {
        if self.peek() == Some(expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("Beklenen {:?}, bulunan {:?}", expected, self.peek()))
        }
    }

    fn parse_comparison(&mut self) -> Result<(), String> {
        self.parse_add_sub()?;
        loop {
            let op = match self.peek() {
                Some(Token::Lt) => BinOp::Lt,
                Some(Token::Le) => BinOp::Le,
                Some(Token::Gt) => BinOp::Gt,
                Some(Token::Ge) => BinOp::Ge,
                Some(Token::EqEq) => BinOp::Eq,
                Some(Token::Ne) => BinOp::Ne,
                _ => break,
            };
            self.pos += 1;
            self.parse_add_sub()?;
            self.emit(FormulaOp::Binary(op))?;
        }
        Ok(())
    }

    fn parse_add_sub(&mut self) -> Result<(), String> {
        self.parse_mul_div()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinOp::Add,
                Some(Token::Minus) => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            self.parse_mul_div()?;
            self.emit(FormulaOp::Binary(op))?;
        }
        Ok(())
    }

    fn parse_mul_div(&mut self) -> Result<(), String> {
        self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinOp::Mul,
                Some(Token::Slash) => BinOp::Div,
                _ => break,
            };
            self.pos += 1;
            self.parse_unary()?;
            self.emit(FormulaOp::Binary(op))?;
        }
        Ok(())
    }

    fn parse_unary(&mut self) -> Result<(), String> {
        match self.peek() {
            Some(Token::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.pos += 1;
                self.parse_unary()?;
                self.emit(FormulaOp::Unary(Func1::Neg))
            }
            Some(Token::Bang) => {
                self.pos += 1;
                self.parse_unary()?;
                self.emit(FormulaOp::Unary(Func1::Not))
            }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Result<(), String> {
        self.parse_primary()?;
        if let Some(Token::Caret) = self.peek() {
            self.pos += 1;
            // Sağdan birleşimli üs alma: 2^3^2 = 2^(3^2)
            self.parse_unary()?;
            self.emit(FormulaOp::Binary(BinOp::Pow))?;
        }
        Ok(())
    }

    fn parse_primary(&mut self) -> Result<(), String> {
        let tok = self
            .bump()
            .cloned()
            .ok_or_else(|| "Formül beklenmedik şekilde sona erdi.".to_string())?;
        match tok {
            Token::Num(v) => self.emit(FormulaOp::PushConst(v)),
            Token::LParen => {
                self.parse_comparison()?;
                self.expect(&Token::RParen)
            }
            Token::Ident(name) => {
                if self.peek() == Some(&Token::LParen) {
                    self.pos += 1;
                    self.parse_call(&name)
                } else {
                    match name.as_str() {
                        "t" | "time" | "zaman" => self.emit(FormulaOp::PushVar(VarId::T)),
                        "x" | "pos" | "position" | "konum" => {
                            self.emit(FormulaOp::PushVar(VarId::X))
                        }
                        "f" | "force" | "kuvvet" => self.emit(FormulaOp::PushVar(VarId::F)),
                        "cycle" | "dongu" => self.emit(FormulaOp::PushVar(VarId::Cycle)),
                        "pi" => self.emit(FormulaOp::PushConst(PI)),
                        "e" => self.emit(FormulaOp::PushConst(E)),
                        _ => Err(format!("Bilinmeyen değişken veya sabit: '{name}'")),
                    }
                }
            }
            other => Err(format!("İfade başlangıcında beklenmeyen token: {other:?}")),
        }
    }

    fn parse_call(&mut self, name: &str) -> Result<(), String> {
        let mut argc = 0usize;
        if self.peek() != Some(&Token::RParen) {
            loop {
                self.parse_comparison()?;
                argc += 1;
                if self.peek() == Some(&Token::Comma) {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
        self.expect(&Token::RParen)?;

        match (name, argc) {
            ("sin", 1) => self.emit(FormulaOp::Unary(Func1::Sin)),
            ("cos", 1) => self.emit(FormulaOp::Unary(Func1::Cos)),
            ("tan", 1) => self.emit(FormulaOp::Unary(Func1::Tan)),
            ("asin", 1) => self.emit(FormulaOp::Unary(Func1::Asin)),
            ("acos", 1) => self.emit(FormulaOp::Unary(Func1::Acos)),
            ("atan", 1) => self.emit(FormulaOp::Unary(Func1::Atan)),
            ("abs", 1) => self.emit(FormulaOp::Unary(Func1::Abs)),
            ("sqrt", 1) => self.emit(FormulaOp::Unary(Func1::Sqrt)),
            ("exp", 1) => self.emit(FormulaOp::Unary(Func1::Exp)),
            ("ln", 1) => self.emit(FormulaOp::Unary(Func1::Ln)),
            ("log10", 1) => self.emit(FormulaOp::Unary(Func1::Log10)),
            ("step", 1) => self.emit(FormulaOp::Unary(Func1::Step)),
            ("ramp", 1) => self.emit(FormulaOp::Unary(Func1::Ramp)),
            ("tri", 1) => self.emit(FormulaOp::Unary(Func1::Tri)),
            ("sq", 1) => self.emit(FormulaOp::Unary(Func1::Sq)),
            ("s_curve", 1) => self.emit(FormulaOp::Unary(Func1::SCurve)),
            ("pow", 2) => self.emit(FormulaOp::Binary(BinOp::Pow)),
            ("min", 2) => self.emit(FormulaOp::Binary(BinOp::Min)),
            ("max", 2) => self.emit(FormulaOp::Binary(BinOp::Max)),
            ("clamp", 3) => self.emit(FormulaOp::Ternary(TernaryOp::Clamp)),
            ("if", 3) => self.emit(FormulaOp::Ternary(TernaryOp::If)),
            _ => Err(format!(
                "Bilinmeyen fonksiyon veya hatalı argüman sayısı: {name}({argc})"
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formula_evaluates_math_and_conditionals() {
        let f = CompiledFormula::compile("25 + 20 * sin(2 * pi * 0.5 * t)").unwrap();
        let v = f.eval(FormulaVars {
            t: 0.5,
            ..Default::default()
        });
        assert!((v - 45.0).abs() < 1e-6, "got {v}");

        let f2 = CompiledFormula::compile("if(x < 10, 0.8 * x, 8 + 0.2 * (x - 10))").unwrap();
        assert!((f2.eval(FormulaVars { x: 5.0, ..Default::default() }) - 4.0).abs() < 1e-9);
        assert!((f2.eval(FormulaVars { x: 20.0, ..Default::default() }) - 10.0).abs() < 1e-9);

        // Türkçe değişken adı testi
        let f3 = CompiledFormula::compile("clamp(1.2 * konum, -40, 40)").unwrap();
        assert!((f3.eval(FormulaVars { x: 50.0, ..Default::default() }) - 40.0).abs() < 1e-9);
    }

    #[test]
    fn formula_sanitizes_division_by_zero_and_domain_errors() {
        let f = CompiledFormula::compile("10 / 0 + sqrt(-5) + ln(-1)").unwrap();
        let v = f.eval(FormulaVars::default());
        assert!(v.is_finite() && v == 0.0);
    }

    #[test]
    fn formula_derivatives_match_analytical() {
        let f = CompiledFormula::compile("10 * sin(2 * t)").unwrap();
        let pt = f.eval_with_derivatives(FormulaVars::default(), IndepVar::Time);
        assert!((pt.value - 0.0).abs() < 1e-6);
        assert!((pt.vel - 20.0).abs() < 1e-3);
    }
}
