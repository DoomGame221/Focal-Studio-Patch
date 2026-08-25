//! Parser for RealLive Scenarios.
//!
//! Transforms token streams into AST representation with operator precedence,
//! function signature resolution, dialogue normalization, and control-flow graphs.

use crate::compiler::ast::*;
use crate::compiler::lexer::{Token, TokenKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    SyntaxError(String, u32),
    UnclosedQuote(String, u32),
    UndefinedLabel(String, u32),
    UnexpectedToken(String, u32),
    UnexpectedEof(u32),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SyntaxError(msg, line) => write!(f, "Syntax error at line {line}: {msg}"),
            Self::UnclosedQuote(msg, line) => write!(f, "Unclosed quote at line {line}: {msg}"),
            Self::UndefinedLabel(label, line) => write!(f, "Undefined label '@{label}' at line {line}"),
            Self::UnexpectedToken(tok, line) => write!(f, "Unexpected token '{tok}' at line {line}"),
            Self::UnexpectedEof(line) => write!(f, "Unexpected end of file at line {line}"),
        }
    }
}

impl std::error::Error for ParseError {}

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    scene_id: u32,
    current_line: u32,
}

impl Parser {
    pub fn new(tokens: Vec<Token>, scene_id: u32) -> Self {
        Self {
            tokens,
            pos: 0,
            scene_id,
            current_line: 1,
        }
    }

    fn peek(&self) -> &Token {
        if self.pos < self.tokens.len() {
            &self.tokens[self.pos]
        } else {
            self.tokens.last().unwrap()
        }
    }

    fn advance(&mut self) -> &Token {
        let idx = self.pos;
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
        &self.tokens[idx.min(self.tokens.len() - 1)]
    }

    fn skip_newlines(&mut self) {
        while self.peek().kind == TokenKind::Newline {
            self.advance();
        }
    }

    /// Parses the entire token stream into a Scenario AST.
    pub fn parse(&mut self) -> Result<Scenario, ParseError> {
        let mut scenario = Scenario::new(self.scene_id);

        while self.peek().kind != TokenKind::Eof {
            self.skip_newlines();
            if self.peek().kind == TokenKind::Eof {
                break;
            }

            let tok = self.peek().clone();
            self.current_line = tok.line;

            match &tok.kind {
                TokenKind::Directive(name) => {
                    self.advance(); // consume directive
                    self.parse_directive(&mut scenario, name)?;
                }
                TokenKind::Tag(tag) => {
                    // Check if tag is an opcode tag like `<0:Jmp:00000, 0>` or dialogue tag `<0000>`
                    if tag.contains(':') {
                        let stmt = self.parse_opcode_tag_statement(tag)?;
                        scenario.statements.push(stmt);
                    } else {
                        let stmt = self.parse_dialogue_statement(tag)?;
                        scenario.statements.push(stmt);
                    }
                }
                TokenKind::Label(lbl) => {
                    self.advance();
                    scenario.statements.push(Stmt::Label {
                        name: lbl.clone(),
                        line_no: tok.line,
                    });
                }
                TokenKind::Ident(ident) => {
                    let stmt = self.parse_ident_statement(ident)?;
                    scenario.statements.push(stmt);
                }
                TokenKind::Speaker(spk) => {
                    // Standalone speaker starting dialogue without <tag>
                    let stmt = self.parse_speaker_dialogue(spk)?;
                    scenario.statements.push(stmt);
                }
                TokenKind::DialogueText(text) => {
                    self.advance();
                    scenario.statements.push(Stmt::Dialogue {
                        tag: format!("<{:04}>", scenario.statements.len()),
                        line_no: tok.line,
                        speaker: None,
                        text: text.clone(),
                    });
                }
                TokenKind::Punct(';') => {
                    self.advance(); // empty statement
                }
                TokenKind::Newline => {
                    self.advance();
                }
                _ => {
                    return Err(ParseError::UnexpectedToken(
                        format!("{:?}", tok.kind),
                        tok.line,
                    ));
                }
            }
        }

        Ok(scenario)
    }

    fn parse_directive(&mut self, scenario: &mut Scenario, name: &str) -> Result<(), ParseError> {
        let line = self.current_line;
        match name.to_ascii_lowercase().as_str() {
            "character" => {
                if let TokenKind::Str(char_name) = &self.peek().kind {
                    scenario.characters.push(char_name.clone());
                    self.advance();
                } else if let TokenKind::Ident(char_name) = &self.peek().kind {
                    scenario.characters.push(char_name.clone());
                    self.advance();
                }
            }
            "val_0x2c" => {
                if let TokenKind::Int(val) = self.peek().kind {
                    scenario.val_0x2c = val;
                    scenario.val_0x30 = val + 3;
                    self.advance();
                }
            }
            "val_0x30" => {
                if let TokenKind::Int(val) = self.peek().kind {
                    scenario.val_0x30 = val;
                    self.advance();
                }
            }
            "entrypoint" => {
                if let TokenKind::Int(idx) = self.peek().kind {
                    let ep_idx = idx as usize;
                    if ep_idx < 100 {
                        scenario.entry_points[ep_idx] = Some(format!("{:03}", ep_idx));
                    }
                    self.advance();
                    scenario.statements.push(Stmt::Entrypoint {
                        index: ep_idx as u32,
                        name: Some(format!("{:03}", ep_idx)),
                        line_no: line,
                    });
                } else if let TokenKind::Label(lbl) = &self.peek().kind {
                    scenario.statements.push(Stmt::Entrypoint {
                        index: 0,
                        name: Some(lbl.clone()),
                        line_no: line,
                    });
                    self.advance();
                }
            }
            "line" => {
                if let TokenKind::Int(line_val) = self.peek().kind {
                    self.current_line = line_val as u32;
                    self.advance();
                }
            }
            "file" | "resource" | "res" => {
                // Consume resource string/tag if present
                if let TokenKind::Str(_) | TokenKind::Tag(_) | TokenKind::Ident(_) = &self.peek().kind {
                    self.advance();
                }
            }
            _ => {
                // Unknown directive: consume rest of line
                while self.peek().kind != TokenKind::Newline && self.peek().kind != TokenKind::Eof {
                    self.advance();
                }
            }
        }
        Ok(())
    }

    fn parse_dialogue_statement(&mut self, tag: &str) -> Result<Stmt, ParseError> {
        let line = self.current_line;
        self.advance(); // consume tag

        let mut speaker = None;
        let mut text = String::new();

        // Check if next token is speaker `[Speaker]` or `\{Speaker}`
        if let TokenKind::Speaker(spk) = &self.peek().kind {
            speaker = Some(spk.clone());
            self.advance();
        }

        // Collect dialogue text until newline / EOF / next tag
        while self.peek().kind != TokenKind::Newline && self.peek().kind != TokenKind::Eof {
            match &self.peek().kind {
                TokenKind::DialogueText(t) => {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(t);
                    self.advance();
                }
                TokenKind::Ident(id) => {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(id);
                    self.advance();
                }
                TokenKind::Str(s) => {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(s);
                    self.advance();
                }
                TokenKind::Int(i) => {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(&i.to_string());
                    self.advance();
                }
                TokenKind::Punct(p) => {
                    text.push(*p);
                    self.advance();
                }
                TokenKind::Op(op) => {
                    let s = match op {
                        BinaryOp::Mul => "*",
                        BinaryOp::Add => "+",
                        BinaryOp::Sub => "-",
                        BinaryOp::Div => "/",
                        BinaryOp::Mod => "%",
                        BinaryOp::BitAnd => "&",
                        BinaryOp::BitOr => "|",
                        BinaryOp::BitXor => "^",
                        BinaryOp::Shl => "<<",
                        BinaryOp::Shr => ">>",
                        BinaryOp::AssignAdd => "+=",
                        BinaryOp::AssignSub => "-=",
                        BinaryOp::AssignMul => "*=",
                        BinaryOp::AssignDiv => "/=",
                        BinaryOp::AssignMod => "%=",
                        BinaryOp::AssignAnd => "&=",
                        BinaryOp::AssignOr => "|=",
                        BinaryOp::AssignXor => "^=",
                        BinaryOp::AssignShl => "<<=",
                        BinaryOp::AssignShr => ">>=",
                        BinaryOp::Assign => "=",
                        BinaryOp::Eq => "==",
                        BinaryOp::Ne => "!=",
                        BinaryOp::Le => "<=",
                        BinaryOp::Lt => "<",
                        BinaryOp::Ge => ">=",
                        BinaryOp::Gt => ">",
                        BinaryOp::LogicalAnd => "&&",
                        BinaryOp::LogicalOr => "||",
                    };
                    text.push_str(s);
                    self.advance();
                }
                TokenKind::Label(lbl) => {
                    text.push('@');
                    text.push_str(lbl);
                    self.advance();
                }
                TokenKind::Speaker(spk) if speaker.is_none() => {
                    speaker = Some(spk.clone());
                    self.advance();
                }
                TokenKind::Speaker(spk) => {
                    text.push_str(&format!("[{spk}]"));
                    self.advance();
                }
                _ => {
                    break;
                }
            }
        }

        Ok(Stmt::Dialogue {
            tag: tag.to_string(),
            line_no: line,
            speaker,
            text,
        })
    }

    fn parse_speaker_dialogue(&mut self, speaker: &str) -> Result<Stmt, ParseError> {
        let line = self.current_line;
        self.advance(); // consume speaker

        let mut text = String::new();
        while self.peek().kind != TokenKind::Newline && self.peek().kind != TokenKind::Eof {
            match &self.peek().kind {
                TokenKind::DialogueText(t) => {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(t);
                    self.advance();
                }
                TokenKind::Ident(id) => {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(id);
                    self.advance();
                }
                TokenKind::Str(s) => {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(s);
                    self.advance();
                }
                TokenKind::Punct(p) => {
                    text.push(*p);
                    self.advance();
                }
                TokenKind::Op(op) => {
                    let s = match op {
                        BinaryOp::Mul => "*",
                        BinaryOp::Add => "+",
                        BinaryOp::Sub => "-",
                        BinaryOp::Div => "/",
                        BinaryOp::Mod => "%",
                        BinaryOp::BitAnd => "&",
                        BinaryOp::BitOr => "|",
                        BinaryOp::BitXor => "^",
                        BinaryOp::Shl => "<<",
                        BinaryOp::Shr => ">>",
                        BinaryOp::AssignAdd => "+=",
                        BinaryOp::AssignSub => "-=",
                        BinaryOp::AssignMul => "*=",
                        BinaryOp::AssignDiv => "/=",
                        BinaryOp::AssignMod => "%=",
                        BinaryOp::AssignAnd => "&=",
                        BinaryOp::AssignOr => "|=",
                        BinaryOp::AssignXor => "^=",
                        BinaryOp::AssignShl => "<<=",
                        BinaryOp::AssignShr => ">>=",
                        BinaryOp::Assign => "=",
                        BinaryOp::Eq => "==",
                        BinaryOp::Ne => "!=",
                        BinaryOp::Le => "<=",
                        BinaryOp::Lt => "<",
                        BinaryOp::Ge => ">=",
                        BinaryOp::Gt => ">",
                        BinaryOp::LogicalAnd => "&&",
                        BinaryOp::LogicalOr => "||",
                    };
                    text.push_str(s);
                    self.advance();
                }
                TokenKind::Label(lbl) => {
                    text.push('@');
                    text.push_str(lbl);
                    self.advance();
                }
                _ => break,
            }
        }

        Ok(Stmt::Dialogue {
            tag: format!("<{:04}>", line),
            line_no: line,
            speaker: Some(speaker.to_string()),
            text,
        })
    }

    fn parse_opcode_tag_statement(&mut self, tag: &str) -> Result<Stmt, ParseError> {
        let line = self.current_line;
        self.advance(); // consume tag

        let clean = tag.trim_start_matches('<').trim_end_matches('>');
        let parts: Vec<&str> = clean.split(',').collect();
        let main_parts: Vec<&str> = parts[0].split(':').collect();

        if main_parts.len() < 3 {
            return Err(ParseError::SyntaxError(
                format!("Malformed opcode tag '{tag}'"),
                line,
            ));
        }

        let op_type = main_parts[0].trim().parse::<u8>().unwrap_or(0);
        let module = parse_module_name(main_parts[1].trim()).unwrap_or(1);
        let function = main_parts[2].trim().parse::<u16>().unwrap_or(0);
        let overload = if parts.len() > 1 {
            parts[1].trim().parse::<u8>().unwrap_or(0)
        } else {
            0
        };

        // Check for selection block `{ ... }`
        if module == MOD_SEL && self.peek().kind == TokenKind::Punct('{') {
            return self.parse_selection_block(op_type, module, function, overload, line);
        }

        // Parse arguments `( ... )`
        let args = if self.peek().kind == TokenKind::Punct('(') {
            self.parse_argument_list()?
        } else {
            Vec::new()
        };

        let opcode = OpcodeHeader::new(op_type, module, function, args.len() as u16, overload);
        Ok(Stmt::OpcodeCall {
            opcode,
            args,
            line_no: line,
        })
    }

    fn parse_ident_statement(&mut self, ident: &str) -> Result<Stmt, ParseError> {
        let line = self.current_line;

        match ident {
            "goto" => {
                self.advance();
                let target = self.parse_label_target()?;
                Ok(Stmt::Goto { target, line_no: line })
            }
            "goto_if" => {
                self.advance();
                let condition = self.parse_parenthesized_expr()?;
                let target = self.parse_label_target()?;
                Ok(Stmt::GotoIf {
                    condition,
                    target,
                    line_no: line,
                })
            }
            "goto_unless" => {
                self.advance();
                let condition = self.parse_parenthesized_expr()?;
                let target = self.parse_label_target()?;
                Ok(Stmt::GotoUnless {
                    condition,
                    target,
                    line_no: line,
                })
            }
            "gosub" => {
                self.advance();
                let target = self.parse_label_target()?;
                Ok(Stmt::Gosub { target, line_no: line })
            }
            "gosub_if" => {
                self.advance();
                let condition = self.parse_parenthesized_expr()?;
                let target = self.parse_label_target()?;
                Ok(Stmt::GosubIf {
                    condition,
                    target,
                    line_no: line,
                })
            }
            "gosub_unless" => {
                self.advance();
                let condition = self.parse_parenthesized_expr()?;
                let target = self.parse_label_target()?;
                Ok(Stmt::GosubUnless {
                    condition,
                    target,
                    line_no: line,
                })
            }
            "ret" => {
                self.advance();
                Ok(Stmt::Ret { line_no: line })
            }
            "jump" => {
                self.advance();
                let args = self.parse_argument_list()?;
                if args.is_empty() {
                    return Err(ParseError::SyntaxError("jump requires scenario target argument".to_string(), line));
                }
                let scenario = args[0].clone();
                let entrypoint = args.get(1).cloned();
                Ok(Stmt::Jump {
                    scenario,
                    entrypoint,
                    line_no: line,
                })
            }
            "farcall" => {
                self.advance();
                let args = self.parse_argument_list()?;
                if args.is_empty() {
                    return Err(ParseError::SyntaxError("farcall requires scenario target argument".to_string(), line));
                }
                let scenario = args[0].clone();
                let entrypoint = args.get(1).cloned();
                Ok(Stmt::Farcall {
                    scenario,
                    entrypoint,
                    line_no: line,
                })
            }
            "CallDLL" => {
                self.advance();
                let args = self.parse_argument_list()?;
                if args.is_empty() {
                    return Err(ParseError::SyntaxError("CallDLL requires slot argument".to_string(), line));
                }
                let slot = args[0].clone();
                let call_args = args[1..].to_vec();
                Ok(Stmt::CallDLL {
                    slot,
                    args: call_args,
                    line_no: line,
                })
            }
            "select_s" | "select" => {
                self.advance();
                self.parse_selection_block(0, MOD_SEL, 3, 0, line)
            }
            "halt" => {
                self.advance();
                Ok(Stmt::Halt { line_no: line })
            }
            "pause" => {
                self.advance();
                Ok(Stmt::OpcodeCall {
                    opcode: OpcodeHeader::new(0, MOD_MSG, 17, 0, 0),
                    args: Vec::new(),
                    line_no: line,
                })
            }
            "SET_WAIP_WINDOWCLOSE_ON" => {
                self.advance();
                Ok(Stmt::OpcodeCall {
                    opcode: OpcodeHeader::new(1, MOD_SYS, 210, 0, 0),
                    args: Vec::new(),
                    line_no: line,
                })
            }
            "SET_WAIP_WINDOWCLOSE_OFF" => {
                self.advance();
                Ok(Stmt::OpcodeCall {
                    opcode: OpcodeHeader::new(1, MOD_SYS, 211, 0, 0),
                    args: Vec::new(),
                    line_no: line,
                })
            }
            "SET_GRPCOM_WINDOWCLOSE_ON" => {
                self.advance();
                Ok(Stmt::OpcodeCall {
                    opcode: OpcodeHeader::new(1, MOD_SYS, 215, 0, 0),
                    args: Vec::new(),
                    line_no: line,
                })
            }
            "SET_GRPCOM_WINDOWCLOSE_OFF" => {
                self.advance();
                Ok(Stmt::OpcodeCall {
                    opcode: OpcodeHeader::new(1, MOD_SYS, 216, 0, 0),
                    args: Vec::new(),
                    line_no: line,
                })
            }
            "bgmLoop" => {
                self.advance();
                let args = self.parse_argument_list()?;
                Ok(Stmt::OpcodeCall {
                    opcode: OpcodeHeader::new(1, MOD_BGM, 0, args.len() as u16, 0),
                    args,
                    line_no: line,
                })
            }
            "bgmFadeOut" => {
                self.advance();
                let args = self.parse_argument_list()?;
                Ok(Stmt::OpcodeCall {
                    opcode: OpcodeHeader::new(1, MOD_BGM, 105, args.len() as u16, 0),
                    args,
                    line_no: line,
                })
            }
            "strclear" => {
                self.advance();
                let args = self.parse_argument_list()?;
                Ok(Stmt::OpcodeCall {
                    opcode: OpcodeHeader::new(1, MOD_STR, 1, args.len() as u16, 0),
                    args,
                    line_no: line,
                })
            }
            _ => {
                // Expression statement (e.g. `intA[1000] = ...` or `myFunc(...)`)
                let expr = self.parse_expression()?;
                Ok(Stmt::ExprStmt {
                    expr,
                    line_no: line,
                })
            }
        }
    }

    fn parse_selection_block(
        &mut self,
        op_type: u8,
        module: u8,
        function: u16,
        overload: u8,
        line: u32,
    ) -> Result<Stmt, ParseError> {
        if self.peek().kind != TokenKind::Punct('{') {
            return Err(ParseError::SyntaxError("Expected '{' for selection block".to_string(), line));
        }
        self.advance(); // consume '{'

        let mut choices = Vec::new();
        let mut choice_line = line;

        while self.peek().kind != TokenKind::Punct('}') && self.peek().kind != TokenKind::Eof {
            self.skip_newlines();
            if self.peek().kind == TokenKind::Punct('}') {
                break;
            }

            let mut choice_text = String::new();
            if let TokenKind::Str(s) = &self.peek().kind {
                choice_text = s.clone();
                self.advance();
            } else if let TokenKind::DialogueText(t) = &self.peek().kind {
                choice_text = t.clone();
                self.advance();
            } else if let TokenKind::Ident(id) = &self.peek().kind {
                choice_text = id.clone();
                self.advance();
            }

            // Optional line reference or target
            let target = if let TokenKind::Label(l) = &self.peek().kind {
                let lbl = l.clone();
                self.advance();
                Some(lbl)
            } else {
                None
            };

            choices.push(SelectChoice {
                text: choice_text,
                line_no: choice_line,
                target,
            });
            choice_line += 1;

            if self.peek().kind == TokenKind::Punct(',') || self.peek().kind == TokenKind::Punct(';') {
                self.advance();
            }
        }

        if self.peek().kind != TokenKind::Punct('}') {
            return Err(ParseError::SyntaxError("Unclosed selection block '}'".to_string(), line));
        }
        self.advance(); // consume '}'

        let opcode = OpcodeHeader::new(op_type, module, function, choices.len() as u16, overload);
        Ok(Stmt::Select {
            opcode,
            window: None,
            choices,
            line_no: line,
        })
    }

    fn parse_label_target(&mut self) -> Result<String, ParseError> {
        match &self.peek().kind {
            TokenKind::Label(l) => {
                let target = l.clone();
                self.advance();
                Ok(target)
            }
            TokenKind::Ident(id) => {
                let target = id.clone();
                self.advance();
                Ok(target)
            }
            TokenKind::Int(i) => {
                let target = i.to_string();
                self.advance();
                Ok(target)
            }
            other => Err(ParseError::SyntaxError(
                format!("Expected jump target label, found {:?}", other),
                self.current_line,
            )),
        }
    }

    fn parse_parenthesized_expr(&mut self) -> Result<Expr, ParseError> {
        let line = self.current_line;
        if self.peek().kind != TokenKind::Punct('(') {
            return Err(ParseError::SyntaxError("Expected '(' for expression".to_string(), line));
        }
        self.advance(); // consume '('
        let expr = self.parse_expression()?;
        if self.peek().kind != TokenKind::Punct(')') {
            return Err(ParseError::SyntaxError("Expected ')' closing expression".to_string(), line));
        }
        self.advance(); // consume ')'
        Ok(expr)
    }

    fn parse_argument_list(&mut self) -> Result<Vec<Expr>, ParseError> {
        let line = self.current_line;
        if self.peek().kind != TokenKind::Punct('(') {
            return Ok(Vec::new());
        }
        self.advance(); // consume '('

        let mut args = Vec::new();
        while self.peek().kind != TokenKind::Punct(')') && self.peek().kind != TokenKind::Eof {
            if self.peek().kind == TokenKind::Punct(',') {
                // Omitted argument
                args.push(Expr::Omitted);
                self.advance();
                continue;
            }

            let expr = self.parse_expression()?;
            args.push(expr);

            if self.peek().kind == TokenKind::Punct(',') {
                self.advance();
            } else {
                break;
            }
        }

        if self.peek().kind != TokenKind::Punct(')') {
            return Err(ParseError::SyntaxError("Expected ')' closing argument list".to_string(), line));
        }
        self.advance(); // consume ')'
        Ok(args)
    }

    pub fn parse_expression(&mut self) -> Result<Expr, ParseError> {
        self.parse_assignment_expr()
    }

    fn parse_assignment_expr(&mut self) -> Result<Expr, ParseError> {
        let left = self.parse_logical_or_expr()?;

        if let TokenKind::Op(op) = self.peek().kind {
            if matches!(
                op,
                BinaryOp::Assign
                    | BinaryOp::AssignAdd
                    | BinaryOp::AssignSub
                    | BinaryOp::AssignMul
                    | BinaryOp::AssignDiv
                    | BinaryOp::AssignMod
                    | BinaryOp::AssignAnd
                    | BinaryOp::AssignOr
                    | BinaryOp::AssignXor
                    | BinaryOp::AssignShl
                    | BinaryOp::AssignShr
            ) {
                self.advance();
                let right = self.parse_assignment_expr()?;
                return Ok(Expr::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                });
            }
        }

        Ok(left)
    }

    fn parse_logical_or_expr(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_logical_and_expr()?;

        while let TokenKind::Op(BinaryOp::LogicalOr) = self.peek().kind {
            self.advance();
            let right = self.parse_logical_and_expr()?;
            left = Expr::Binary {
                op: BinaryOp::LogicalOr,
                left: Box::new(left),
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_logical_and_expr(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_comparison_expr()?;

        while let TokenKind::Op(BinaryOp::LogicalAnd) = self.peek().kind {
            self.advance();
            let right = self.parse_comparison_expr()?;
            left = Expr::Binary {
                op: BinaryOp::LogicalAnd,
                left: Box::new(left),
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_comparison_expr(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_arithmetic_expr()?;

        while let TokenKind::Op(op) = self.peek().kind {
            if matches!(
                op,
                BinaryOp::Eq
                    | BinaryOp::Ne
                    | BinaryOp::Lt
                    | BinaryOp::Le
                    | BinaryOp::Gt
                    | BinaryOp::Ge
            ) {
                self.advance();
                let right = self.parse_arithmetic_expr()?;
                left = Expr::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }

        Ok(left)
    }

    fn parse_arithmetic_expr(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_term_expr()?;

        while let TokenKind::Op(op) = self.peek().kind {
            if matches!(
                op,
                BinaryOp::Add
                    | BinaryOp::Sub
                    | BinaryOp::BitOr
                    | BinaryOp::BitXor
                    | BinaryOp::Shl
                    | BinaryOp::Shr
            ) {
                self.advance();
                let right = self.parse_term_expr()?;
                left = Expr::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }

        Ok(left)
    }

    fn parse_term_expr(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_unary_expr()?;

        while let TokenKind::Op(op) = self.peek().kind {
            if matches!(op, BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod | BinaryOp::BitAnd) {
                self.advance();
                let right = self.parse_unary_expr()?;
                left = Expr::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }

        Ok(left)
    }

    fn parse_unary_expr(&mut self) -> Result<Expr, ParseError> {
        if self.peek().kind == TokenKind::Punct('!') {
            self.advance();
            let expr = self.parse_unary_expr()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                expr: Box::new(expr),
            });
        }
        if self.peek().kind == TokenKind::Punct('~') {
            self.advance();
            let expr = self.parse_unary_expr()?;
            return Ok(Expr::Unary {
                op: UnaryOp::BitNot,
                expr: Box::new(expr),
            });
        }
        if let TokenKind::Op(BinaryOp::Sub) = self.peek().kind {
            self.advance();
            let expr = self.parse_unary_expr()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Neg,
                expr: Box::new(expr),
            });
        }

        self.parse_primary_expr()
    }

    fn parse_primary_expr(&mut self) -> Result<Expr, ParseError> {
        let line = self.current_line;
        let tok = self.peek().clone();

        match &tok.kind {
            TokenKind::Int(v) => {
                self.advance();
                Ok(Expr::IntLiteral(*v))
            }
            TokenKind::Str(s) => {
                self.advance();
                Ok(Expr::StringLiteral(s.clone()))
            }
            TokenKind::Punct('(') => {
                self.advance();
                let inner = self.parse_expression()?;
                if self.peek().kind != TokenKind::Punct(')') {
                    return Err(ParseError::SyntaxError("Expected ')' closing expression".to_string(), line));
                }
                self.advance();
                Ok(Expr::Paren(Box::new(inner)))
            }
            TokenKind::Punct('$') => {
                self.advance();
                // Store register $ \xC8
                if let TokenKind::Int(val) = self.peek().kind {
                    if (val as u8) == 0xC8 {
                        self.advance();
                        return Ok(Expr::StoreRegister);
                    }
                }
                // Variable dereference $ <bank> [ <expr> ]
                if let TokenKind::Ident(bank_name) = &self.peek().kind {
                    let bank = parse_bank_name(bank_name).unwrap_or(BANK_INT_A);
                    self.advance();
                    if self.peek().kind == TokenKind::Punct('[') {
                        self.advance();
                        let idx = self.parse_expression()?;
                        if self.peek().kind != TokenKind::Punct(']') {
                            return Err(ParseError::SyntaxError("Expected ']' closing index".to_string(), line));
                        }
                        self.advance();
                        return Ok(Expr::VarDeref {
                            bank,
                            index: Box::new(idx),
                        });
                    }
                }
                Ok(Expr::StoreRegister)
            }
            TokenKind::Ident(ident) => {
                self.advance();
                // Check if variable array dereference: `intA[1000]`
                if let Some(bank) = parse_bank_name(ident) {
                    if self.peek().kind == TokenKind::Punct('[') {
                        self.advance(); // consume '['
                        let index_expr = self.parse_expression()?;
                        if self.peek().kind != TokenKind::Punct(']') {
                            return Err(ParseError::SyntaxError("Expected ']' closing variable array index".to_string(), line));
                        }
                        self.advance(); // consume ']'
                        return Ok(Expr::VarDeref {
                            bank,
                            index: Box::new(index_expr),
                        });
                    }
                }

                // Check if function call: `strcmp(a, b)`
                if self.peek().kind == TokenKind::Punct('(') {
                    let args = self.parse_argument_list()?;
                    let opcode = match ident.as_str() {
                        "strcmp" => OpcodeHeader::new(1, MOD_STR, 4, args.len() as u16, 0),
                        "strlen" => OpcodeHeader::new(1, MOD_STR, 3, args.len() as u16, 0),
                        _ => OpcodeHeader::new(0, MOD_SYS, 0, args.len() as u16, 0),
                    };
                    return Ok(Expr::Call { opcode, args });
                }

                // Ident as string/constant fallback
                Ok(Expr::StringLiteral(ident.clone()))
            }
            _ => Err(ParseError::UnexpectedToken(format!("{:?}", tok.kind), line)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::lexer::Lexer;

    #[test]
    fn test_parse_simple_dialogue() {
        let src = "<0000> [Nagisa] Hello World\n<0001> Goodbye";
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens, 414);
        let scenario = parser.parse().unwrap();
        assert_eq!(scenario.statements.len(), 2);
    }

    #[test]
    fn test_parse_jumps_and_expressions() {
        let src = "intA[1000] = 5\ngoto_if (intA[1000] == 5) @1\n@1\nret";
        let mut lexer = Lexer::new(src);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens, 414);
        let scenario = parser.parse().unwrap();
        assert_eq!(scenario.statements.len(), 4);
    }
}
