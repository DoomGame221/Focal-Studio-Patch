//! Abstract Syntax Tree (AST), Opcode Definitions, Variable Banks, and Operators.
//!
//! Represents RealLive scenario elements, bytecode instruction headers, expression trees,
//! variable dereferences, and control-flow statements.

use std::convert::TryInto;

// Module Constants
pub const MOD_JMP: u8 = 1;
pub const MOD_SEL: u8 = 2;
pub const MOD_MSG: u8 = 3;
pub const MOD_SYS: u8 = 4;
pub const MOD_STR: u8 = 10;
pub const MOD_MEM: u8 = 11;
pub const MOD_BGM: u8 = 20;
pub const MOD_PCM: u8 = 21;
pub const MOD_SE: u8 = 22;
pub const MOD_KOE: u8 = 23;
pub const MOD_SCR: u8 = 30;
pub const MOD_GRP: u8 = 31;

// Variable Bank Constants
pub const BANK_INT_A: u8 = 0x00;
pub const BANK_INT_B: u8 = 0x01;
pub const BANK_INT_C: u8 = 0x02;
pub const BANK_INT_D: u8 = 0x03;
pub const BANK_INT_E: u8 = 0x04;
pub const BANK_INT_F: u8 = 0x05;
pub const BANK_INT_G: u8 = 0x06;
pub const BANK_STR_K: u8 = 0x0A;
pub const BANK_INT_L: u8 = 0x0B;
pub const BANK_STR_M: u8 = 0x0C;
pub const BANK_STR_S: u8 = 0x12;
pub const BANK_INT_Z: u8 = 0x19;

// Operator Encodings (prefixed by 0x5C in bytecode expressions)
pub const OP_ADD: u8 = 0x00;
pub const OP_SUB: u8 = 0x01;
pub const OP_MUL: u8 = 0x02;
pub const OP_DIV: u8 = 0x03;
pub const OP_MOD: u8 = 0x04;
pub const OP_BIT_AND: u8 = 0x05;
pub const OP_BIT_OR: u8 = 0x06;
pub const OP_BIT_XOR: u8 = 0x07;
pub const OP_SHL: u8 = 0x08;
pub const OP_SHR: u8 = 0x09;
pub const OP_ASSIGN_ADD: u8 = 0x14;
pub const OP_ASSIGN_SUB: u8 = 0x15;
pub const OP_ASSIGN_MUL: u8 = 0x16;
pub const OP_ASSIGN_DIV: u8 = 0x17;
pub const OP_ASSIGN_MOD: u8 = 0x18;
pub const OP_ASSIGN_AND: u8 = 0x19;
pub const OP_ASSIGN_OR: u8 = 0x1A;
pub const OP_ASSIGN_XOR: u8 = 0x1B;
pub const OP_ASSIGN_SHL: u8 = 0x1C;
pub const OP_ASSIGN_SHR: u8 = 0x1D;
pub const OP_ASSIGN: u8 = 0x1E;
pub const OP_EQ: u8 = 0x28;
pub const OP_NE: u8 = 0x29;
pub const OP_LE: u8 = 0x2A;
pub const OP_LT: u8 = 0x2B;
pub const OP_GE: u8 = 0x2C;
pub const OP_GT: u8 = 0x2D;
pub const OP_LOGICAL_AND: u8 = 0x3C;
pub const OP_LOGICAL_OR: u8 = 0x3D;

/// RealLive 8-byte opcode header representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpcodeHeader {
    pub op_type: u8,
    pub module: u8,
    pub function: u16,
    pub argc: u16,
    pub overload: u8,
}

impl OpcodeHeader {
    pub const PREAMBLE: u8 = b'#'; // 0x23

    pub fn new(op_type: u8, module: u8, function: u16, argc: u16, overload: u8) -> Self {
        Self {
            op_type,
            module,
            function,
            argc,
            overload,
        }
    }

    /// Serializes the opcode header into its canonical 8-byte layout.
    pub fn to_bytes(&self) -> [u8; 8] {
        let mut out = [0u8; 8];
        out[0] = Self::PREAMBLE;
        out[1] = self.op_type;
        out[2] = self.module;
        out[3..5].copy_from_slice(&self.function.to_le_bytes());
        out[5..7].copy_from_slice(&self.argc.to_le_bytes());
        out[7] = self.overload;
        out
    }

    /// Parses an 8-byte opcode header from a byte slice.
    pub fn parse(data: &[u8]) -> Result<Self, &'static str> {
        if data.len() < 8 {
            return Err("Buffer too short for 8-byte opcode (< 8 bytes)");
        }
        if data[0] != Self::PREAMBLE {
            return Err("Invalid opcode preamble (expected '#'/0x23)");
        }
        let op_type = data[1];
        let module = data[2];
        let function = u16::from_le_bytes(data[3..5].try_into().unwrap());
        let argc = u16::from_le_bytes(data[5..7].try_into().unwrap());
        let overload = data[7];

        Ok(Self {
            op_type,
            module,
            function,
            argc,
            overload,
        })
    }
}

/// Resolves a module name string (e.g. "Jmp", "Sel", "Msg", "Sys", "Str", "Bgm") to module ID.
pub fn parse_module_name(name: &str) -> Option<u8> {
    if let Ok(num) = name.parse::<u8>() {
        return Some(num);
    }
    match name.to_ascii_lowercase().as_str() {
        "jmp" => Some(MOD_JMP),
        "sel" => Some(MOD_SEL),
        "msg" => Some(MOD_MSG),
        "sys" => Some(MOD_SYS),
        "str" => Some(MOD_STR),
        "mem" => Some(MOD_MEM),
        "bgm" => Some(MOD_BGM),
        "pcm" => Some(MOD_PCM),
        "se" => Some(MOD_SE),
        "koe" => Some(MOD_KOE),
        "scr" => Some(MOD_SCR),
        "grp" => Some(MOD_GRP),
        _ => None,
    }
}

/// Resolves a variable bank name (e.g. "intA", "intB", "strK", "strS", "intZ") to bank byte.
pub fn parse_bank_name(name: &str) -> Option<u8> {
    match name {
        "intA" | "A" => Some(BANK_INT_A),
        "intB" | "B" => Some(BANK_INT_B),
        "intC" | "C" => Some(BANK_INT_C),
        "intD" | "D" => Some(BANK_INT_D),
        "intE" | "E" => Some(BANK_INT_E),
        "intF" | "F" => Some(BANK_INT_F),
        "intG" | "G" => Some(BANK_INT_G),
        "strK" | "K" => Some(BANK_STR_K),
        "intL" | "L" => Some(BANK_INT_L),
        "strM" | "M" => Some(BANK_STR_M),
        "strS" | "S" => Some(BANK_STR_S),
        "intZ" | "Z" => Some(BANK_INT_Z),
        _ => None,
    }
}

/// Binary and Assignment Operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    AssignAdd,
    AssignSub,
    AssignMul,
    AssignDiv,
    AssignMod,
    AssignAnd,
    AssignOr,
    AssignXor,
    AssignShl,
    AssignShr,
    Assign,
    Eq,
    Ne,
    Le,
    Lt,
    Ge,
    Gt,
    LogicalAnd,
    LogicalOr,
}

impl BinaryOp {
    /// Returns the 1-byte opcode code for this operator (to follow 0x5C).
    pub fn code(&self) -> u8 {
        match self {
            Self::Add => OP_ADD,
            Self::Sub => OP_SUB,
            Self::Mul => OP_MUL,
            Self::Div => OP_DIV,
            Self::Mod => OP_MOD,
            Self::BitAnd => OP_BIT_AND,
            Self::BitOr => OP_BIT_OR,
            Self::BitXor => OP_BIT_XOR,
            Self::Shl => OP_SHL,
            Self::Shr => OP_SHR,
            Self::AssignAdd => OP_ASSIGN_ADD,
            Self::AssignSub => OP_ASSIGN_SUB,
            Self::AssignMul => OP_ASSIGN_MUL,
            Self::AssignDiv => OP_ASSIGN_DIV,
            Self::AssignMod => OP_ASSIGN_MOD,
            Self::AssignAnd => OP_ASSIGN_AND,
            Self::AssignOr => OP_ASSIGN_OR,
            Self::AssignXor => OP_ASSIGN_XOR,
            Self::AssignShl => OP_ASSIGN_SHL,
            Self::AssignShr => OP_ASSIGN_SHR,
            Self::Assign => OP_ASSIGN,
            Self::Eq => OP_EQ,
            Self::Ne => OP_NE,
            Self::Le => OP_LE,
            Self::Lt => OP_LT,
            Self::Ge => OP_GE,
            Self::Gt => OP_GT,
            Self::LogicalAnd => OP_LOGICAL_AND,
            Self::LogicalOr => OP_LOGICAL_OR,
        }
    }

    pub fn from_symbol(sym: &str) -> Option<Self> {
        match sym {
            "+" => Some(Self::Add),
            "-" => Some(Self::Sub),
            "*" => Some(Self::Mul),
            "/" => Some(Self::Div),
            "%" => Some(Self::Mod),
            "&" => Some(Self::BitAnd),
            "|" => Some(Self::BitOr),
            "^" => Some(Self::BitXor),
            "<<" => Some(Self::Shl),
            ">>" => Some(Self::Shr),
            "+=" => Some(Self::AssignAdd),
            "-=" => Some(Self::AssignSub),
            "*=" => Some(Self::AssignMul),
            "/=" => Some(Self::AssignDiv),
            "%=" => Some(Self::AssignMod),
            "&=" => Some(Self::AssignAnd),
            "|=" => Some(Self::AssignOr),
            "^=" => Some(Self::AssignXor),
            "<<=" => Some(Self::AssignShl),
            ">>=" => Some(Self::AssignShr),
            "=" => Some(Self::Assign),
            "==" => Some(Self::Eq),
            "!=" => Some(Self::Ne),
            "<=" => Some(Self::Le),
            "<" => Some(Self::Lt),
            ">=" => Some(Self::Ge),
            ">" => Some(Self::Gt),
            "&&" => Some(Self::LogicalAnd),
            "||" => Some(Self::LogicalOr),
            _ => None,
        }
    }
}

/// Unary Operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
    BitNot,
}

/// RealLive Expression Node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// Integer literal ($ \xFF <i32 LE>)
    IntLiteral(i32),
    /// String literal (encoded as Shift-JIS / Gaiji)
    StringLiteral(String),
    /// Variable dereference ($ <bank> [ <index> ])
    VarDeref { bank: u8, index: Box<Expr> },
    /// Store register ($ \xC8)
    StoreRegister,
    /// Binary operation (left \op right)
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// Unary operation
    Unary { op: UnaryOp, expr: Box<Expr> },
    /// Function / Opcode call expression
    Call {
        opcode: OpcodeHeader,
        args: Vec<Expr>,
    },
    /// Parenthesized expression
    Paren(Box<Expr>),
    /// Omitted argument slot in parameter list
    Omitted,
}

/// Selection Choice entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectChoice {
    pub text: String,
    pub line_no: u32,
    pub target: Option<String>,
}

/// Directive Types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Directive {
    Character(String),
    Entrypoint(u32),
    Val0x2c(i32),
    Val0x30(i32),
    Line(u32),
    Resource(String),
    File(String),
}

/// Scenario Statement Node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    /// Dialogue text line `<tag> [Speaker] text`
    Dialogue {
        tag: String,
        line_no: u32,
        speaker: Option<String>,
        text: String,
    },
    /// In-scenario jump label `@label_name`
    Label { name: String, line_no: u32 },
    /// Entrypoint declaration
    Entrypoint {
        index: u32,
        name: Option<String>,
        line_no: u32,
    },
    /// Unconditional jump: goto @target
    Goto { target: String, line_no: u32 },
    /// Conditional jump: goto_if (cond) @target
    GotoIf {
        condition: Expr,
        target: String,
        line_no: u32,
    },
    /// Inverted conditional jump: goto_unless (cond) @target
    GotoUnless {
        condition: Expr,
        target: String,
        line_no: u32,
    },
    /// Subroutine call: gosub @target
    Gosub { target: String, line_no: u32 },
    /// Conditional subroutine call: gosub_if (cond) @target
    GosubIf {
        condition: Expr,
        target: String,
        line_no: u32,
    },
    /// Inverted conditional subroutine call: gosub_unless (cond) @target
    GosubUnless {
        condition: Expr,
        target: String,
        line_no: u32,
    },
    /// Subroutine return: ret
    Ret { line_no: u32 },
    /// External scenario jump: jump(scenario, [entrypoint])
    Jump {
        scenario: Expr,
        entrypoint: Option<Expr>,
        line_no: u32,
    },
    /// External scenario call: farcall(scenario, [entrypoint])
    Farcall {
        scenario: Expr,
        entrypoint: Option<Expr>,
        line_no: u32,
    },
    /// DLL function call: CallDLL(slot, arg1, ...)
    CallDLL {
        slot: Expr,
        args: Vec<Expr>,
        line_no: u32,
    },
    /// Standard opcode call: `<type:module:func, overload>(args...)`
    OpcodeCall {
        opcode: OpcodeHeader,
        args: Vec<Expr>,
        line_no: u32,
    },
    /// Expression statement (e.g. `intA[0] = 1` or `strS[1000] = 'KURO'`)
    ExprStmt { expr: Expr, line_no: u32 },
    /// Selection menu block: `select_s { "Option 1" \n "Option 2" }`
    Select {
        opcode: OpcodeHeader,
        window: Option<Expr>,
        choices: Vec<SelectChoice>,
        line_no: u32,
    },
    /// Immediate halt
    Halt { line_no: u32 },
    /// Scenario header directive
    Directive(Directive),
    /// Raw unparsed bytecode snippet
    RawBytes(Vec<u8>),
}

/// Scenario AST Container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    pub scene_id: u32,
    pub characters: Vec<String>,
    pub val_0x2c: i32,
    pub val_0x30: i32,
    pub entry_points: [Option<String>; 100],
    pub statements: Vec<Stmt>,
}

impl Scenario {
    pub fn new(scene_id: u32) -> Self {
        let mut entry_points: [Option<String>; 100] = std::array::from_fn(|_| None);
        entry_points[0] = Some("000".to_string()); // Default entrypoint 0
        Self {
            scene_id,
            characters: Vec::new(),
            val_0x2c: 0,
            val_0x30: 3,
            entry_points,
            statements: Vec::new(),
        }
    }
}
