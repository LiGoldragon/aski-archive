/// Span in source text.
pub type Span = std::ops::Range<usize>;

/// A spanned AST node.
#[derive(Debug, Clone, PartialEq)]
pub struct Spanned<T> {
    pub node: T,
    pub span: Span,
}

impl<T> Spanned<T> {
    pub fn new(node: T, span: Span) -> Self {
        Self { node, span }
    }
}

/// Top-level item in an aski v0.6 source file.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Domain declaration: `Name (Variant1 Variant2 ...)`
    Domain(DomainDecl),
    /// Struct declaration: `Name { Field Type ... }`
    Struct(StructDecl),
    /// Trait declaration: `Name ([method signatures])`
    Trait(TraitDecl),
    /// Trait implementation: `TraitName [TypeName [methods]]`
    TraitImpl(TraitImplDecl),
    /// Inherent impl: `TypeName [methods]`
    InherentImpl(InherentImplDecl),
    /// Function: `name(@Input) ReturnType [ body ]`
    Function(FunctionDecl),
    /// Constant: `!Name Type {value}`
    Const(ConstDecl),
    /// Main entry point: `Main [ body ]`
    Main(MainDecl),
}

/// Domain (enum) declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct DomainDecl {
    pub name: String,
    pub variants: Vec<Variant>,
    pub span: Span,
}

/// A variant in a domain.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub name: String,
    /// Optional wrapped type: `Some(T)` wraps T.
    pub wraps: Option<TypeRef>,
    pub span: Span,
}

/// Struct declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct StructDecl {
    pub name: String,
    pub fields: Vec<Field>,
    pub span: Span,
}

/// A field (sub-type) in a struct.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub type_ref: TypeRef,
    pub span: Span,
}

/// Trait declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct TraitDecl {
    pub name: String,
    pub methods: Vec<MethodSig>,
    pub span: Span,
}

/// Trait implementation block.
#[derive(Debug, Clone, PartialEq)]
pub struct TraitImplDecl {
    pub trait_name: String,
    pub impls: Vec<TypeImpl>,
    pub span: Span,
}

/// A single type's implementation of a trait.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeImpl {
    pub target: String,
    pub methods: Vec<MethodDef>,
    pub span: Span,
}

/// Inherent impl block (methods on a type, no trait).
#[derive(Debug, Clone, PartialEq)]
pub struct InherentImplDecl {
    pub type_name: String,
    pub methods: Vec<MethodDef>,
    pub span: Span,
}

/// Method signature (in trait declarations).
#[derive(Debug, Clone, PartialEq)]
pub struct MethodSig {
    pub name: String,
    pub params: Vec<Param>,
    pub output: Option<TypeRef>,
    pub span: Span,
}

/// Method definition (in impl blocks).
#[derive(Debug, Clone, PartialEq)]
pub struct MethodDef {
    pub name: String,
    pub params: Vec<Param>,
    pub output: Option<TypeRef>,
    pub body: Body,
    pub span: Span,
}

/// Function declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub output: Option<TypeRef>,
    pub body: Body,
    pub span: Span,
}

/// Constant declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstDecl {
    pub name: String,
    pub type_ref: TypeRef,
    pub value: Option<Body>,
    pub span: Span,
}

/// Main entry point.
#[derive(Debug, Clone, PartialEq)]
pub struct MainDecl {
    pub body: Body,
    pub span: Span,
}

/// A parameter in a function/method signature.
/// v0.6: `@Type`, `:@Self`, `~@Self`, `@Name Type`
#[derive(Debug, Clone, PartialEq)]
pub enum Param {
    /// `@Type` — owned instance of a named struct type
    Owned(String),
    /// `@Name Type` — named param with explicit type
    Named(String, TypeRef),
    /// `:@Self` — immutable borrow of self
    BorrowSelf,
    /// `~@Self` — mutable borrow of self
    MutBorrowSelf,
    /// `:@Type` — immutable borrow of a type
    Borrow(String),
    /// `~@Type` — mutable borrow of a type
    MutBorrow(String),
}

/// A type reference (may be parameterized, borrowed, etc.)
#[derive(Debug, Clone, PartialEq)]
pub enum TypeRef {
    /// Simple named type: `U32`, `String`
    Named(String),
    /// Parameterized type: `Vec{T}`
    Parameterized(String, Vec<TypeRef>),
    /// Self type
    SelfType,
}

impl TypeRef {
    pub fn name(&self) -> &str {
        match self {
            TypeRef::Named(n) => n,
            TypeRef::Parameterized(n, _) => n,
            TypeRef::SelfType => "Self",
        }
    }
}

/// Function/method body.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// Stub: `___`
    Stub,
    /// Sequence of expressions.
    Block(Vec<Spanned<Expr>>),
}

/// Expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// Binding declaration: `@Name Type` (just declares, no value yet)
    BindingDecl(String, TypeRef),
    /// Binding construction: `@Name.new([expr])` — assigns value to previously declared binding
    BindingNew(String, Box<Spanned<Expr>>),
    /// Instance reference: `@Type` or `@Name`
    InstanceRef(String),
    /// Return: `^expr`
    Return(Box<Spanned<Expr>>),
    /// Field/method access: `expr.name`
    Access(Box<Spanned<Expr>>, String),
    /// Universal match: `(| targets (pattern) result ... |)`
    MatchExpr(MatchExprData),
    /// Inline evaluation: `[expr expr ...]` — Luna brackets
    InlineEval(Vec<Spanned<Expr>>),
    /// Binary op
    BinOp(Box<Spanned<Expr>>, BinOp, Box<Spanned<Expr>>),
    /// Literal integer
    IntLit(i64),
    /// Literal float
    FloatLit(f64),
    /// Literal string
    StringLit(String),
    /// Const reference: `!Name`
    ConstRef(String),
    /// Stub: `___`
    Stub,
    /// Grouped: `(expr)`
    Group(Box<Spanned<Expr>>),
    /// StdOut: `StdOut expr`
    StdOut(Box<Spanned<Expr>>),
    /// Bare PascalCase name (variant, type, etc.)
    BareName(String),
    /// Function call: `funcName(args...)`
    FnCall(String, Vec<Spanned<Expr>>),
    /// Struct construction: `TypeName(Field(val) Field(val))`
    StructConstruct(String, Vec<(String, Spanned<Expr>)>),
    /// Method call with arguments: `expr.method(args...)`
    MethodCall(Box<Spanned<Expr>>, String, Vec<Spanned<Expr>>),
}

/// Data for a universal match expression: `(| targets (pattern) result ... |)`
#[derive(Debug, Clone, PartialEq)]
pub struct MatchExprData {
    /// Match targets: `@Instance`, etc.
    pub targets: Vec<Spanned<Expr>>,
    /// Match arms: `(pattern) result`
    pub arms: Vec<MatchArm>,
}

/// Binary operator.
#[derive(Debug, Clone, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Neq,
    Lt,
    Gt,
    Lte,
    Gte,
    And,
    Or,
}

/// Match arm in a `(| ... |)` expression.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub patterns: Vec<Pattern>,
    pub body: Vec<Spanned<Expr>>,
    pub span: Span,
}

/// Pattern in a match arm.
#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    /// Variant name: `Fire`
    Variant(String),
    /// Bool literal in pattern: `True` / `False`
    BoolLit(bool),
    /// Wildcard: `_`
    Wildcard,
}
