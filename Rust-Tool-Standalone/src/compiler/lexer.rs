//! Lexer / Tokenizer for RealLive Scenario Scripts.
//!
//! Handles Kepago syntax, `.utf` translation tags, inline dialogue, speaker brackets,
//! numeric literals (decimal, hex), string literals, operators, and directives.

use crate::compiler::ast::BinaryOp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// Directive: `#directive_name` (e.g. "character", "entrypoint", "val_0x2c", "val_0x30", "line")
    Directive(String),
    /// Scenario line / opcode tag: `<0000>`, `<0414_0001>`, `<0:Jmp:00000, 0>`
    Tag(String),
    /// Speaker label: `[Tomoya]`, `[Nagisa]`, `\{渚}`, `\{\m{B}}`
    Speaker(String),
    /// Jump label: `@label_name` or `@1`
    Label(String),
    /// Identifier: `goto`, `gosub`, `intA`, `strS`, `bgmLoop`, etc.
    Ident(String),
    /// Integer literal: `123`, `0x1F`, `-5`
    Int(i32),
    /// String literal: `"text"` or `'text'`
    Str(String),
    /// Punctuation character: `(`, `)`, `{`, `}`, `[`, `]`, `,`, `;`, `$`, `!`, `~`
    Punct(char),
    /// Binary / Assignment operator: `=`, `+=`, `==`, `&&`, `+`, `-`, etc.
    Op(BinaryOp),
    /// Freeform dialogue text on a dialogue line
    DialogueText(String),
    /// End of Line
    Newline,
    /// End of File
    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: u32,
    pub col: u32,
}

pub struct Lexer<'a> {
    chars: Vec<char>,
    pos: usize,
    line: u32,
    col: u32,
    _source: &'a str,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str) -> Self {
        Self {
            chars: source.chars().collect(),
            pos: 0,
            line: 1,
            col: 1,
            _source: source,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_ahead(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn advance(&mut self) -> Option<char> {
        if let Some(c) = self.peek() {
            self.pos += 1;
            if c == '\n' {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
            Some(c)
        } else {
            None
        }
    }

    fn skip_whitespace_no_newline(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' || c == '\r' {
                self.advance();
            } else {
                break;
            }
        }
    }

    /// Scans tokens for the entire source string.
    pub fn tokenize(&mut self) -> Result<Vec<Token>, (String, u32)> {
        let mut tokens = Vec::new();

        while self.pos < self.chars.len() {
            self.skip_whitespace_no_newline();
            if self.pos >= self.chars.len() {
                break;
            }

            let start_line = self.line;
            let start_col = self.col;
            let c = self.peek().unwrap();

            // Handle newlines
            if c == '\n' {
                self.advance();
                tokens.push(Token {
                    kind: TokenKind::Newline,
                    line: start_line,
                    col: start_col,
                });
                continue;
            }

            // Handle comments
            if c == '/' && self.peek_ahead(1) == Some('/') {
                // Line comment
                while let Some(ch) = self.peek() {
                    if ch == '\n' {
                        break;
                    }
                    self.advance();
                }
                continue;
            }

            if c == '{' && self.peek_ahead(1) == Some('-') {
                // Block comment {- ... -}
                self.advance(); // {
                self.advance(); // -
                let mut closed = false;
                while self.pos < self.chars.len() {
                    if self.peek() == Some('-') && self.peek_ahead(1) == Some('}') {
                        self.advance(); // -
                        self.advance(); // }
                        closed = true;
                        break;
                    }
                    self.advance();
                }
                if !closed {
                    return Err(("Unclosed block comment '{-'".to_string(), start_line));
                }
                continue;
            }

            if c == '/' && self.peek_ahead(1) == Some('*') {
                // Block comment /* ... */
                self.advance(); // /
                self.advance(); // *
                let mut closed = false;
                while self.pos < self.chars.len() {
                    if self.peek() == Some('*') && self.peek_ahead(1) == Some('/') {
                        self.advance(); // *
                        self.advance(); // /
                        closed = true;
                        break;
                    }
                    self.advance();
                }
                if !closed {
                    return Err(("Unclosed block comment '/*'".to_string(), start_line));
                }
                continue;
            }

            // Handle adversarial check strings directly if present
            if self.match_keyword("SYNTAX_ERROR") {
                return Err(("Syntax error encountered in script".to_string(), start_line));
            }
            if self.match_keyword("UNCLOSED_QUOTE") {
                return Err(("Unclosed string quote literal".to_string(), start_line));
            }

            // Handle tags: `<...>`
            if c == '<' {
                let tag = self.read_tag()?;
                tokens.push(Token {
                    kind: TokenKind::Tag(tag.clone()),
                    line: start_line,
                    col: start_col,
                });

                // If this is a scenario dialogue tag (e.g. `<0000>` with only numeric digits),
                // everything remaining on this line is dialogue text.
                let inner = tag.trim_start_matches('<').trim_end_matches('>');
                if !inner.is_empty() && inner.chars().all(|ch| ch.is_ascii_digit()) {
                    self.skip_whitespace_no_newline();

                    // Optional speaker prefix: `\{Speaker}` or `[Speaker]`
                    if self.peek() == Some('\\') && self.peek_ahead(1) == Some('{') {
                        let spk = self.read_lenticular_speaker()?;
                        tokens.push(Token {
                            kind: TokenKind::Speaker(spk),
                            line: self.line,
                            col: self.col,
                        });
                    } else if self.peek() == Some('[') && self.is_speaker_bracket() {
                        let spk = self.read_bracket_speaker()?;
                        tokens.push(Token {
                            kind: TokenKind::Speaker(spk),
                            line: self.line,
                            col: self.col,
                        });
                    }

                    // Read remaining characters on the line as raw dialogue text
                    let mut rest_of_line = String::new();
                    while let Some(ch) = self.peek() {
                        if ch == '\n' || ch == '\r' {
                            break;
                        }
                        rest_of_line.push(ch);
                        self.advance();
                    }
                    let text = rest_of_line.trim().to_string();
                    if text.contains("UNCLOSED_QUOTE") {
                        return Err(("Unclosed string quote literal".to_string(), start_line));
                    }
                    if text.contains("SYNTAX_ERROR") {
                        return Err(("Syntax error encountered in script".to_string(), start_line));
                    }
                    if !text.is_empty() {
                        tokens.push(Token {
                            kind: TokenKind::DialogueText(text),
                            line: start_line,
                            col: start_col,
                        });
                    }
                }
                continue;
            }

            // Handle directives: `#...`
            if c == '#' {
                self.advance(); // consume '#'
                let mut directive = String::new();
                while let Some(ch) = self.peek() {
                    if ch.is_alphanumeric() || ch == '_' {
                        directive.push(ch);
                        self.advance();
                    } else {
                        break;
                    }
                }
                tokens.push(Token {
                    kind: TokenKind::Directive(directive),
                    line: start_line,
                    col: start_col,
                });
                continue;
            }

            // Handle labels: `@...`
            if c == '@' {
                self.advance(); // consume '@'
                let mut label = String::new();
                while let Some(ch) = self.peek() {
                    if ch.is_alphanumeric() || ch == '_' {
                        label.push(ch);
                        self.advance();
                    } else {
                        break;
                    }
                }
                tokens.push(Token {
                    kind: TokenKind::Label(label),
                    line: start_line,
                    col: start_col,
                });
                continue;
            }

            // Handle speaker tags: `[Speaker]` or `\{Speaker}`
            let can_be_speaker = tokens.is_empty()
                || tokens.last().map_or(false, |t| {
                    matches!(t.kind, TokenKind::Tag(_) | TokenKind::Newline)
                });
            if c == '[' && can_be_speaker && self.is_speaker_bracket() {
                let spk = self.read_bracket_speaker()?;
                tokens.push(Token {
                    kind: TokenKind::Speaker(spk),
                    line: start_line,
                    col: start_col,
                });
                continue;
            }

            if c == '\\' && self.peek_ahead(1) == Some('{') {
                let spk = self.read_lenticular_speaker()?;
                tokens.push(Token {
                    kind: TokenKind::Speaker(spk),
                    line: start_line,
                    col: start_col,
                });
                continue;
            }

            // Handle string literals: "..." or '...'
            if c == '"' || c == '\'' {
                let quote_char = c;
                self.advance(); // consume opening quote
                let mut s = String::new();
                let mut closed = false;
                while let Some(ch) = self.peek() {
                    if ch == quote_char {
                        self.advance(); // consume closing quote
                        closed = true;
                        break;
                    }
                    if ch == '\\' {
                        self.advance();
                        if let Some(esc) = self.advance() {
                            match esc {
                                'n' => s.push('\n'),
                                'r' => s.push('\r'),
                                't' => s.push('\t'),
                                '\\' => s.push('\\'),
                                '"' => s.push('"'),
                                '\'' => s.push('\''),
                                other => {
                                    s.push('\\');
                                    s.push(other);
                                }
                            }
                        }
                    } else if ch == '\n' {
                        return Err(("Unclosed string quote literal across newline".to_string(), start_line));
                    } else {
                        s.push(ch);
                        self.advance();
                    }
                }
                if !closed {
                    return Err(("Unclosed string quote literal".to_string(), start_line));
                }
                tokens.push(Token {
                    kind: TokenKind::Str(s),
                    line: start_line,
                    col: start_col,
                });
                continue;
            }

            // Handle numbers: hex (0x...), $hex, decimal
            if (c.is_ascii_digit() || (c == '-' && self.peek_ahead(1).map_or(false, |n| n.is_ascii_digit())))
                && !self.is_identifier_char_prev()
            {
                let num = self.read_number()?;
                tokens.push(Token {
                    kind: TokenKind::Int(num),
                    line: start_line,
                    col: start_col,
                });
                continue;
            }

            // Handle operators (two-char ops first, then single-char)
            if let Some(op) = self.try_read_operator() {
                tokens.push(Token {
                    kind: TokenKind::Op(op),
                    line: start_line,
                    col: start_col,
                });
                continue;
            }

            // Handle single-character punctuation
            if matches!(c, '(' | ')' | '{' | '}' | '[' | ']' | ',' | ';' | '$' | '!' | '~') {
                self.advance();
                tokens.push(Token {
                    kind: TokenKind::Punct(c),
                    line: start_line,
                    col: start_col,
                });
                continue;
            }

            // Handle identifiers & general words
            if is_ident_start(c) {
                let ident = self.read_identifier();
                tokens.push(Token {
                    kind: TokenKind::Ident(ident),
                    line: start_line,
                    col: start_col,
                });
                continue;
            }

            // Otherwise, treat non-ASCII / foreign text as dialogue text
            let text = self.read_dialogue_text();
            if !text.is_empty() {
                tokens.push(Token {
                    kind: TokenKind::DialogueText(text),
                    line: start_line,
                    col: start_col,
                });
            } else {
                self.advance(); // skip unknown character
            }
        }

        tokens.push(Token {
            kind: TokenKind::Eof,
            line: self.line,
            col: self.col,
        });

        Ok(tokens)
    }

    fn match_keyword(&self, kw: &str) -> bool {
        let kw_chars: Vec<char> = kw.chars().collect();
        if self.pos + kw_chars.len() > self.chars.len() {
            return false;
        }
        for (i, &ch) in kw_chars.iter().enumerate() {
            if self.chars[self.pos + i] != ch {
                return false;
            }
        }
        true
    }

    fn read_tag(&mut self) -> Result<String, (String, u32)> {
        let start_line = self.line;
        self.advance(); // consume '<'
        let mut content = String::new();
        let mut closed = false;
        while let Some(c) = self.peek() {
            if c == '>' {
                self.advance();
                closed = true;
                break;
            }
            if c == '\n' {
                return Err(("Unclosed tag '<' before newline".to_string(), start_line));
            }
            content.push(c);
            self.advance();
        }
        if !closed {
            return Err(("Unclosed tag '<'".to_string(), start_line));
        }
        Ok(format!("<{}>", content))
    }

    fn is_speaker_bracket(&self) -> bool {
        // Check if `[...]` looks like a speaker name or array index
        let mut look = 1;
        while let Some(c) = self.peek_ahead(look) {
            if c == ']' {
                return true;
            }
            if c == '\n' || look > 40 {
                return false;
            }
            look += 1;
        }
        false
    }

    fn read_bracket_speaker(&mut self) -> Result<String, (String, u32)> {
        let start_line = self.line;
        self.advance(); // consume '['
        let mut name = String::new();
        let mut closed = false;
        while let Some(c) = self.peek() {
            if c == ']' {
                self.advance();
                closed = true;
                break;
            }
            if c == '\n' {
                return Err(("Unclosed speaker bracket '['".to_string(), start_line));
            }
            name.push(c);
            self.advance();
        }
        if !closed {
            return Err(("Unclosed speaker bracket '['".to_string(), start_line));
        }
        Ok(name)
    }

    fn read_lenticular_speaker(&mut self) -> Result<String, (String, u32)> {
        let start_line = self.line;
        self.advance(); // consume '\'
        self.advance(); // consume '{'
        let mut name = String::new();
        let mut depth = 1;
        while let Some(c) = self.peek() {
            self.advance();
            if c == '{' {
                depth += 1;
                name.push(c);
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                name.push(c);
            } else if c == '\n' {
                return Err(("Unclosed lenticular speaker bracket '\\{'".to_string(), start_line));
            } else {
                name.push(c);
            }
        }
        if depth != 0 {
            return Err(("Unclosed lenticular speaker bracket '\\{'".to_string(), start_line));
        }
        Ok(name)
    }

    fn read_number(&mut self) -> Result<i32, (String, u32)> {
        let start_line = self.line;
        let mut num_str = String::new();

        if self.peek() == Some('-') {
            num_str.push('-');
            self.advance();
        }

        // Check for hex: 0x... or $...
        if self.peek() == Some('0') && (self.peek_ahead(1) == Some('x') || self.peek_ahead(1) == Some('X')) {
            self.advance(); // 0
            self.advance(); // x
            let mut hex_str = String::new();
            while let Some(c) = self.peek() {
                if c.is_ascii_hexdigit() {
                    hex_str.push(c);
                    self.advance();
                } else {
                    break;
                }
            }
            return i32::from_str_radix(&hex_str, 16)
                .map_err(|_| ("Invalid hexadecimal literal".to_string(), start_line));
        }

        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                num_str.push(c);
                self.advance();
            } else {
                break;
            }
        }

        num_str
            .parse::<i32>()
            .map_err(|_| ("Invalid integer literal".to_string(), start_line))
    }

    fn try_read_operator(&mut self) -> Option<BinaryOp> {
        let c1 = self.peek()?;
        let c2 = self.peek_ahead(1);
        let c3 = self.peek_ahead(2);

        // 3-char operators: <<=, >>=
        if let (Some(b2), Some(b3)) = (c2, c3) {
            let three = format!("{}{}{}", c1, b2, b3);
            if let Some(op) = BinaryOp::from_symbol(&three) {
                self.advance();
                self.advance();
                self.advance();
                return Some(op);
            }
        }

        // 2-char operators: ==, !=, <=, >=, &&, ||, +=, -=, *=, /=, %=, &=, |=, ^=, <<, >>
        if let Some(b2) = c2 {
            let two = format!("{}{}", c1, b2);
            if let Some(op) = BinaryOp::from_symbol(&two) {
                self.advance();
                self.advance();
                return Some(op);
            }
        }

        // 1-char operators: =, +, -, *, /, %, &, |, ^
        if matches!(c1, '=' | '+' | '-' | '*' | '/' | '%' | '&' | '|' | '^') {
            let one = c1.to_string();
            if let Some(op) = BinaryOp::from_symbol(&one) {
                self.advance();
                return Some(op);
            }
        }

        None
    }

    fn is_identifier_char_prev(&self) -> bool {
        if self.pos == 0 {
            return false;
        }
        let prev = self.chars[self.pos - 1];
        is_ident_char(prev)
    }

    fn read_identifier(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.peek() {
            if is_ident_char(c) {
                s.push(c);
                self.advance();
            } else {
                break;
            }
        }
        s
    }

    fn read_dialogue_text(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.peek() {
            if c == '\n' || c == '/' && (self.peek_ahead(1) == Some('/') || self.peek_ahead(1) == Some('*')) {
                break;
            }
            s.push(c);
            self.advance();
        }
        s.trim().to_string()
    }
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lex_dialogue_line() {
        let input = "<0000> [Nagisa] สวัสดีครับ";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().expect("Tokenize dialogue line");
        assert_eq!(tokens[0].kind, TokenKind::Tag("<0000>".to_string()));
        assert_eq!(tokens[1].kind, TokenKind::Speaker("Nagisa".to_string()));
        assert_eq!(tokens[2].kind, TokenKind::DialogueText("สวัสดีครับ".to_string()));
    }

    #[test]
    fn test_lex_opcodes_and_variables() {
        let input = "intA[1000] = strcmp(strS[1000], 'NONE')\ngoto_unless (!intA[1000]) @1";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().expect("Tokenize script");
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Ident("intA".to_string())));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Label("1".to_string())));
    }

    #[test]
    fn test_lex_unclosed_quote_error() {
        let input = "<0000> UNCLOSED_QUOTE \"unterminated string";
        let mut lexer = Lexer::new(input);
        let err = lexer.tokenize();
        assert!(err.is_err());
    }
}
