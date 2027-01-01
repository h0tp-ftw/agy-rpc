use std::collections::BTreeMap;
use std::fmt::Write as FmtWrite;
use std::io::Read;

#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            JsonValue::Number(n) => Some(*n),
            JsonValue::String(s) => s.trim().parse::<f64>().ok(),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            JsonValue::Number(n) if n.is_finite() => Some(*n as i64),
            JsonValue::String(s) => s
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .map(|n| n as i64),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        match self {
            JsonValue::Object(m) => Some(m),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.as_object()?.get(key)
    }

    pub fn to_json_string(&self) -> String {
        let mut out = String::with_capacity(128);
        self.write_to(&mut out, None, 0);
        out
    }

    pub fn to_json_pretty(&self) -> String {
        let mut out = String::with_capacity(256);
        self.write_to(&mut out, Some(2), 0);
        out
    }

    fn write_to(&self, out: &mut String, indent: Option<usize>, depth: usize) {
        match self {
            JsonValue::Null => out.push_str("null"),
            JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            JsonValue::Number(n) => {
                if !n.is_finite() {
                    out.push_str("null");
                } else if n.fract() == 0.0 && *n >= (i64::MIN as f64) && *n <= (i64::MAX as f64) {
                    let _ = write!(out, "{}", *n as i64);
                } else {
                    let _ = write!(out, "{}", n);
                }
            }
            JsonValue::String(s) => write_escaped_string(out, s),
            JsonValue::Array(arr) => {
                out.push('[');
                for (i, item) in arr.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    if let Some(step) = indent {
                        out.push('\n');
                        push_spaces(out, (depth + 1) * step);
                    }
                    item.write_to(out, indent, depth + 1);
                }
                if !arr.is_empty() {
                    if let Some(step) = indent {
                        out.push('\n');
                        push_spaces(out, depth * step);
                    }
                }
                out.push(']');
            }
            JsonValue::Object(map) => {
                out.push('{');
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    if let Some(step) = indent {
                        out.push('\n');
                        push_spaces(out, (depth + 1) * step);
                    }
                    write_escaped_string(out, k);
                    if indent.is_some() {
                        out.push_str(": ");
                    } else {
                        out.push(':');
                    }
                    v.write_to(out, indent, depth + 1);
                }
                if !map.is_empty() {
                    if let Some(step) = indent {
                        out.push('\n');
                        push_spaces(out, depth * step);
                    }
                }
                out.push('}');
            }
        }
    }
}

fn push_spaces(out: &mut String, n: usize) {
    for _ in 0..n {
        out.push(' ');
    }
}

pub fn write_escaped_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn parse(input: &str) -> Result<JsonValue, String> {
    let trimmed = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut parser = SliceParser {
        bytes: trimmed.as_bytes(),
        pos: 0,
    };
    let val = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("trailing characters at byte {}", parser.pos));
    }
    Ok(val)
}

struct SliceParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

const MAX_DEPTH: usize = 64;

impl<'a> SliceParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let b = self.bytes.get(self.pos).copied()?;
        self.pos += 1;
        Some(b)
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > MAX_DEPTH {
            return Err("JSON nesting depth exceeded".into());
        }
        self.skip_ws();
        match self.peek() {
            Some(b'"') => Ok(JsonValue::String(self.parse_string()?)),
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b't') => self.parse_literal(b"true", JsonValue::Bool(true)),
            Some(b'f') => self.parse_literal(b"false", JsonValue::Bool(false)),
            Some(b'n') => self.parse_literal(b"null", JsonValue::Null),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            Some(c) => Err(format!("unexpected byte 0x{:02x} at {}", c, self.pos)),
            None => Err("unexpected end of JSON input".into()),
        }
    }

    fn parse_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, String> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid literal at byte {}", self.pos))
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("invalid number at byte {}", self.pos)),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("invalid fraction at byte {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(format!("invalid exponent at byte {}", self.pos));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        let n = s.parse::<f64>().map_err(|e| e.to_string())?;
        Ok(JsonValue::Number(n))
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("truncated \\u escape".into());
        }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| "invalid utf8 in \\u escape".to_string())?;
        self.pos += 4;
        u16::from_str_radix(s, 16).map_err(|_| format!("invalid hex escape: {}", s))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.next() != Some(b'"') {
            return Err("expected '\"'".into());
        }
        let mut out = String::new();
        while let Some(b) = self.next() {
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self.next().ok_or("truncated escape")?;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\x08'),
                        b'f' => out.push('\x0c'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.bytes.get(self.pos..self.pos + 2) == Some(b"\\u") {
                                    self.pos += 2;
                                    let low = self.parse_hex4()?;
                                    if (0xDC00..=0xDFFF).contains(&low) {
                                        let combined = 0x10000
                                            + (((code as u32 - 0xD800) << 10)
                                                | (low as u32 - 0xDC00));
                                        if let Some(ch) = char::from_u32(combined) {
                                            out.push(ch);
                                        }
                                    } else {
                                        out.push('\u{FFFD}');
                                    }
                                } else {
                                    out.push('\u{FFFD}');
                                }
                            } else if let Some(ch) = char::from_u32(code as u32) {
                                out.push(ch);
                            } else {
                                out.push('\u{FFFD}');
                            }
                        }
                        _ => return Err(format!("invalid escape \\{}", esc as char)),
                    }
                }
                b if b < 0x20 => return Err("unescaped control character in string".into()),
                b if b < 0x80 => out.push(b as char),
                first => {
                    let start = self.pos - 1;
                    let width = if first & 0xE0 == 0xC0 {
                        2
                    } else if first & 0xF0 == 0xE0 {
                        3
                    } else if first & 0xF8 == 0xF0 {
                        4
                    } else {
                        return Err("invalid utf-8 lead byte".into());
                    };
                    if start + width > self.bytes.len() {
                        return Err("truncated utf-8 sequence".into());
                    }
                    let slice = std::str::from_utf8(&self.bytes[start..start + width])
                        .map_err(|e| e.to_string())?;
                    out.push_str(slice);
                    self.pos = start + width;
                }
            }
        }
        Err("unterminated string".into())
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.next() {
                Some(b',') => continue,
                Some(b']') => return Ok(JsonValue::Array(items)),
                _ => return Err(format!("expected ',' or ']' at byte {}", self.pos)),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.next() != Some(b':') {
                return Err(format!("expected ':' at byte {}", self.pos));
            }
            let val = self.parse_value(depth)?;
            map.insert(key, val);
            self.skip_ws();
            match self.next() {
                Some(b',') => continue,
                Some(b'}') => return Ok(JsonValue::Object(map)),
                _ => return Err(format!("expected ',' or '}}' at byte {}", self.pos)),
            }
        }
    }
}

/// Extracted hook payload fields parsed via a streaming reader that skips large
/// unneeded fields (such as `toolCall.args`, `toolOutput`, `lastUserInput`)
/// without allocating them in memory.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct HookPayload {
    pub hook_event_name: String,
    pub workspace_paths: Vec<String>,
    pub model_name: String,
    pub conversation_id: String,
    pub tool_name: String,
}

pub fn parse_hook_payload<R: Read>(reader: R) -> Result<HookPayload, String> {
    let mut sp = StreamParser::new(reader);
    sp.skip_bom_and_ws()?;
    if sp.peek()? != Some(b'{') {
        return Err("expected JSON object".into());
    }
    sp.bump()?;
    let mut out = HookPayload::default();
    sp.skip_ws()?;
    if sp.peek()? == Some(b'}') {
        sp.bump()?;
        return Ok(out);
    }
    loop {
        sp.skip_ws()?;
        let key = sp.parse_string(256)?;
        sp.skip_ws()?;
        if sp.bump()? != Some(b':') {
            return Err("expected ':'".into());
        }
        sp.skip_ws()?;
        match key.as_str() {
            "hookEventName" => {
                if sp.peek()? == Some(b'"') {
                    out.hook_event_name = sp.parse_string(128)?;
                } else {
                    sp.skip_value(0)?;
                }
            }
            "modelName" => {
                if sp.peek()? == Some(b'"') {
                    out.model_name = sp.parse_string(256)?;
                } else {
                    sp.skip_value(0)?;
                }
            }
            "conversationId" => {
                if sp.peek()? == Some(b'"') {
                    out.conversation_id = sp.parse_string(256)?;
                } else {
                    sp.skip_value(0)?;
                }
            }
            "workspacePaths" => {
                if sp.peek()? == Some(b'[') {
                    sp.bump()?;
                    sp.skip_ws()?;
                    if sp.peek()? == Some(b']') {
                        sp.bump()?;
                    } else {
                        loop {
                            sp.skip_ws()?;
                            if sp.peek()? == Some(b'"') && out.workspace_paths.len() < 4 {
                                out.workspace_paths.push(sp.parse_string(2048)?);
                            } else {
                                sp.skip_value(0)?;
                            }
                            sp.skip_ws()?;
                            match sp.bump()? {
                                Some(b',') => continue,
                                Some(b']') => break,
                                _ => return Err("expected ',' or ']' in workspacePaths".into()),
                            }
                        }
                    }
                } else {
                    sp.skip_value(0)?;
                }
            }
            "toolCall" => {
                if sp.peek()? == Some(b'{') {
                    sp.bump()?;
                    sp.skip_ws()?;
                    if sp.peek()? == Some(b'}') {
                        sp.bump()?;
                    } else {
                        loop {
                            sp.skip_ws()?;
                            let subkey = sp.parse_string(128)?;
                            sp.skip_ws()?;
                            if sp.bump()? != Some(b':') {
                                return Err("expected ':' in toolCall".into());
                            }
                            sp.skip_ws()?;
                            if subkey == "name" && sp.peek()? == Some(b'"') {
                                out.tool_name = sp.parse_string(256)?;
                            } else {
                                sp.skip_value(0)?;
                            }
                            sp.skip_ws()?;
                            match sp.bump()? {
                                Some(b',') => continue,
                                Some(b'}') => break,
                                _ => return Err("expected ',' or '}' in toolCall".into()),
                            }
                        }
                    }
                } else {
                    sp.skip_value(0)?;
                }
            }
            _ => sp.skip_value(0)?,
        }
        sp.skip_ws()?;
        match sp.bump()? {
            Some(b',') => continue,
            Some(b'}') => return Ok(out),
            _ => return Err("expected ',' or '}'".into()),
        }
    }
}

struct StreamParser<R: Read> {
    reader: R,
    buf: [u8; 8192],
    pos: usize,
    len: usize,
}

impl<R: Read> StreamParser<R> {
    fn new(reader: R) -> Self {
        Self {
            reader,
            buf: [0u8; 8192],
            pos: 0,
            len: 0,
        }
    }

    fn fill(&mut self) -> Result<bool, String> {
        if self.pos < self.len {
            return Ok(true);
        }
        self.pos = 0;
        self.len = self.reader.read(&mut self.buf).map_err(|e| e.to_string())?;
        Ok(self.len > 0)
    }

    fn peek(&mut self) -> Result<Option<u8>, String> {
        if self.fill()? {
            Ok(Some(self.buf[self.pos]))
        } else {
            Ok(None)
        }
    }

    fn bump(&mut self) -> Result<Option<u8>, String> {
        if self.fill()? {
            let b = self.buf[self.pos];
            self.pos += 1;
            Ok(Some(b))
        } else {
            Ok(None)
        }
    }

    fn skip_bom_and_ws(&mut self) -> Result<(), String> {
        if self.peek()? == Some(0xEF) {
            self.bump()?;
            if self.peek()? == Some(0xBB) {
                self.bump()?;
                if self.peek()? == Some(0xBF) {
                    self.bump()?;
                }
            }
        }
        self.skip_ws()
    }

    fn skip_ws(&mut self) -> Result<(), String> {
        while let Some(b) = self.peek()? {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let mut h = [0u8; 4];
        for slot in &mut h {
            *slot = self.bump()?.ok_or("truncated \\u escape")?;
        }
        let s = std::str::from_utf8(&h).map_err(|_| "invalid hex escape".to_string())?;
        u16::from_str_radix(s, 16).map_err(|_| "invalid hex escape".to_string())
    }

    fn parse_string(&mut self, max_bytes: usize) -> Result<String, String> {
        if self.bump()? != Some(b'"') {
            return Err("expected '\"'".into());
        }
        let mut raw = Vec::with_capacity(64);
        while let Some(b) = self.bump()? {
            match b {
                b'"' => {
                    return String::from_utf8(raw).map_err(|e| e.to_string());
                }
                b'\\' => {
                    let esc = self.bump()?.ok_or("truncated escape")?;
                    let push_ch = |buf: &mut Vec<u8>, ch: char| {
                        let mut tmp = [0u8; 4];
                        let s = ch.encode_utf8(&mut tmp);
                        if buf.len() + s.len() <= max_bytes {
                            buf.extend_from_slice(s.as_bytes());
                        }
                    };
                    match esc {
                        b'"' => push_ch(&mut raw, '"'),
                        b'\\' => push_ch(&mut raw, '\\'),
                        b'/' => push_ch(&mut raw, '/'),
                        b'b' => push_ch(&mut raw, '\x08'),
                        b'f' => push_ch(&mut raw, '\x0c'),
                        b'n' => push_ch(&mut raw, '\n'),
                        b'r' => push_ch(&mut raw, '\r'),
                        b't' => push_ch(&mut raw, '\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.peek()? == Some(b'\\') {
                                    self.bump()?;
                                    if self.peek()? == Some(b'u') {
                                        self.bump()?;
                                        let low = self.parse_hex4()?;
                                        if (0xDC00..=0xDFFF).contains(&low) {
                                            let combined = 0x10000
                                                + (((code as u32 - 0xD800) << 10)
                                                    | (low as u32 - 0xDC00));
                                            push_ch(
                                                &mut raw,
                                                char::from_u32(combined).unwrap_or('\u{FFFD}'),
                                            );
                                        } else {
                                            push_ch(&mut raw, '\u{FFFD}');
                                            if let Some(ch) = char::from_u32(low as u32) {
                                                push_ch(&mut raw, ch);
                                            }
                                        }
                                    } else {
                                        push_ch(&mut raw, '\u{FFFD}');
                                        let next_esc = self.bump()?.ok_or("truncated escape")?;
                                        match next_esc {
                                            b'"' => push_ch(&mut raw, '"'),
                                            b'\\' => push_ch(&mut raw, '\\'),
                                            b'/' => push_ch(&mut raw, '/'),
                                            b'b' => push_ch(&mut raw, '\x08'),
                                            b'f' => push_ch(&mut raw, '\x0c'),
                                            b'n' => push_ch(&mut raw, '\n'),
                                            b'r' => push_ch(&mut raw, '\r'),
                                            b't' => push_ch(&mut raw, '\t'),
                                            _ => return Err("invalid escape".into()),
                                        }
                                    }
                                } else {
                                    push_ch(&mut raw, '\u{FFFD}');
                                }
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                push_ch(&mut raw, '\u{FFFD}');
                            } else if let Some(ch) = char::from_u32(code as u32) {
                                push_ch(&mut raw, ch);
                            }
                        }
                        _ => return Err("invalid escape".into()),
                    }
                }
                other => {
                    if raw.len() < max_bytes {
                        raw.push(other);
                    }
                }
            }
        }
        Err("unterminated string".into())
    }

    fn skip_string(&mut self) -> Result<(), String> {
        if self.bump()? != Some(b'"') {
            return Err("expected '\"'".into());
        }
        while let Some(b) = self.bump()? {
            match b {
                b'"' => return Ok(()),
                b'\\' => {
                    self.bump()?.ok_or("truncated escape")?;
                }
                _ => {}
            }
        }
        Err("unterminated string".into())
    }

    fn skip_value(&mut self, depth: usize) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("JSON nesting depth exceeded".into());
        }
        self.skip_ws()?;
        match self.peek()? {
            Some(b'"') => self.skip_string(),
            Some(b'{') => {
                self.bump()?;
                self.skip_ws()?;
                if self.peek()? == Some(b'}') {
                    self.bump()?;
                    return Ok(());
                }
                loop {
                    self.skip_ws()?;
                    self.skip_string()?;
                    self.skip_ws()?;
                    if self.bump()? != Some(b':') {
                        return Err("expected ':'".into());
                    }
                    self.skip_value(depth + 1)?;
                    self.skip_ws()?;
                    match self.bump()? {
                        Some(b',') => continue,
                        Some(b'}') => return Ok(()),
                        _ => return Err("expected ',' or '}'".into()),
                    }
                }
            }
            Some(b'[') => {
                self.bump()?;
                self.skip_ws()?;
                if self.peek()? == Some(b']') {
                    self.bump()?;
                    return Ok(());
                }
                loop {
                    self.skip_value(depth + 1)?;
                    self.skip_ws()?;
                    match self.bump()? {
                        Some(b',') => continue,
                        Some(b']') => return Ok(()),
                        _ => return Err("expected ',' or ']'".into()),
                    }
                }
            }
            Some(_) => {
                while let Some(b) = self.peek()? {
                    if matches!(b, b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n') {
                        break;
                    }
                    self.pos += 1;
                }
                Ok(())
            }
            None => Err("unexpected EOF".into()),
        }
    }
}
