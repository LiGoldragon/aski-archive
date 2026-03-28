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

/// Top-level item in an aski source file.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Domain declaration: `Name (Variant1 Variant2 ...)`
    Domain(DomainDecl),
    /// Struct declaration: `Name { SubType Type ... }`
    Struct(StructDecl),
    /// Trait declaration: `Name ([method signatures])`
    Trait(TraitDecl),
    /// Trait implementation: `TraitName [TypeName [methods]]`
    TraitImpl(TraitImplDecl),
    /// Inherent impl: `TypeName [methods]`
    InherentImpl(InherentImplDecl),
    /// Function: `name(inputs) ReturnType { body }`
    Function(FunctionDecl),
    /// Constant: `!Name Type {value}`
    Const(ConstDecl),
    /// Type alias: `Name TargetType`
    Alias(AliasDecl),
    /// Refinement type: `Name BaseType #(constraint) ...`
    Refinement(RefinementDecl),
    /// Module: `ModuleName (exports) { contents }`
    Module(ModuleDecl),
    /// Composition matrix: `Name (| ... |)`
    Composition(CompositionDecl),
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
    pub consts: Vec<ConstDecl>,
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
    pub supertraits: Vec<String>,
    pub methods: Vec<MethodSig>,
    pub associated_types: Vec<AssociatedType>,
    pub associated_consts: Vec<ConstDecl>,
    pub generic_params: Vec<GenericParam>,
    pub span: Span,
}

/// Associated type in a trait.
#[derive(Debug, Clone, PartialEq)]
pub struct AssociatedType {
    pub name: String,
    pub generic_params: Vec<GenericParam>,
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
    /// Type name or generic like `{T Display}`.
    pub target: ImplTarget,
    pub methods: Vec<MethodDef>,
    pub associated_types: Vec<(String, TypeRef)>,
    pub associated_consts: Vec<ConstDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ImplTarget {
    Concrete(String),
    Blanket {
        param: String,
        bounds: Vec<String>,
    },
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
    pub inputs: Vec<TypeRef>,
    pub output: Option<TypeRef>,
    pub generic_params: Vec<GenericParam>,
    pub default_body: Option<Body>,
    pub contracts: Vec<Contract>,
    pub span: Span,
}

/// Method definition (in impl blocks).
#[derive(Debug, Clone, PartialEq)]
pub struct MethodDef {
    pub name: String,
    pub inputs: Vec<TypeRef>,
    pub output: Option<TypeRef>,
    pub generic_params: Vec<GenericParam>,
    pub body: Body,
    pub contracts: Vec<Contract>,
    pub span: Span,
}

/// Function declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDecl {
    pub name: String,
    pub inputs: Vec<TypeRef>,
    pub output: Option<TypeRef>,
    pub generic_params: Vec<GenericParam>,
    pub body: Body,
    pub contracts: Vec<Contract>,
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

/// Type alias: `ChartResult{T} Result(T AppError)`
#[derive(Debug, Clone, PartialEq)]
pub struct AliasDecl {
    pub name: String,
    pub generic_params: Vec<GenericParam>,
    pub target: TypeRef,
    pub span: Span,
}

/// Refinement type: `Degree F64 #(@Self >= 0.0)`
#[derive(Debug, Clone, PartialEq)]
pub struct RefinementDecl {
    pub name: String,
    pub base_type: TypeRef,
    pub contracts: Vec<Contract>,
    pub span: Span,
}

/// Module declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleDecl {
    pub name: String,
    pub exports: Vec<String>,
    pub items: Vec<Spanned<Item>>,
    pub span: Span,
}

/// Composition matrix declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct CompositionDecl {
    pub name: String,
    pub factors: Vec<CompositionFactor>,
    pub matrix: Vec<Vec<String>>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompositionFactor {
    pub domain: String,
    pub variants: Vec<String>,
}

/// A type reference (may be parameterized, borrowed, etc.)
#[derive(Debug, Clone, PartialEq)]
pub enum TypeRef {
    /// Simple named type: `U32`, `String`
    Named(String),
    /// Parameterized type: `Vec(T)`, `Result(T E)`
    Parameterized(String, Vec<TypeRef>),
    /// Immutable borrow: `&T` or `&'a T`
    Borrow(Option<String>, Box<TypeRef>),
    /// Mutable borrow: `~T` or `~'a T`
    MutBorrow(Option<String>, Box<TypeRef>),
    /// Self type
    SelfType,
    /// Closure type: `[T | Bool]`
    Closure(Vec<TypeRef>, Box<TypeRef>),
}

impl TypeRef {
    pub fn name(&self) -> &str {
        match self {
            TypeRef::Named(n) => n,
            TypeRef::Parameterized(n, _) => n,
            TypeRef::Borrow(_, inner) => inner.name(),
            TypeRef::MutBorrow(_, inner) => inner.name(),
            TypeRef::SelfType => "Self",
            TypeRef::Closure(_, _) => "<closure>",
        }
    }
}

/// Generic parameter.
#[derive(Debug, Clone, PartialEq)]
pub struct GenericParam {
    pub name: String,
    pub bounds: Vec<String>,
    pub is_lifetime: bool,
}

/// Contract (pre/postcondition).
#[derive(Debug, Clone, PartialEq)]
pub struct Contract {
    pub kind: ContractKind,
    pub condition: Vec<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ContractKind {
    Requires,
    Ensures,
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
    /// Local binding: `Type.new(expr)` or `Type_N.new(expr)`
    Binding(String, Option<u32>, Box<Spanned<Expr>>),
    /// Instance reference: `@Type` or `@Type_N`
    InstanceRef(String, Option<u32>),
    /// Positional reference in match: `@0`, `@1`
    PositionalRef(u32),
    /// Return: `^expr`
    Return(Box<Spanned<Expr>>),
    /// Yield: `>expr`
    YieldExpr(Box<Spanned<Expr>>),
    /// Method/field access: `expr.name`
    Access(Box<Spanned<Expr>>, String),
    /// Function/method call: `name(args)`
    Call(String, Vec<Spanned<Expr>>),
    /// Named instantiation: `Name(args)`
    Instantiation(String, Vec<Spanned<Expr>>),
    /// Universal match: `(| targets (pattern) result ... |)`
    MatchExpr(MatchExprData),
    /// Closure: `[inputs | body]`
    Closure(Vec<TypeRef>, Vec<Spanned<Expr>>),
    /// Inline evaluation: `[expr]` (inside strings or match arms)
    InlineEval(Vec<Spanned<Expr>>),
    /// Binary op
    BinOp(Box<Spanned<Expr>>, BinOp, Box<Spanned<Expr>>),
    /// Literal integer
    IntLit(i64),
    /// Literal float
    FloatLit(f64),
    /// Literal string (may contain $-interpolation)
    StringLit(String),
    /// Error propagation: `expr?`
    Propagate(Box<Spanned<Expr>>),
    /// Loop break: `^[]` or `^[value]` or `^['label]`
    Break(Option<String>, Option<Box<Spanned<Expr>>>),
    /// Loop continue: `>[]` or `>['label]`
    Continue(Option<String>),
    /// For loop: `@Collection [Item | body]`
    ForLoop(Box<Spanned<Expr>>, Vec<TypeRef>, Vec<Spanned<Expr>>),
    /// Infinite loop: `[| body]`
    Loop(Option<String>, Vec<Spanned<Expr>>),
    /// Mutable rebinding: `~@Var.new(expr)`
    MutBind(String, Option<u32>, Box<Spanned<Expr>>),
    /// Mutable method call: `~@Var.method args`
    MutCall(Box<Spanned<Expr>>, String, Vec<Spanned<Expr>>),
    /// Range: `start..end` or `start..=end`
    Range(Box<Spanned<Expr>>, Box<Spanned<Expr>>, bool),
    /// Const reference: `!Name`
    ConstRef(String),
    /// Stub: `___`
    Stub,
    /// Grouped: `(expr)`
    Group(Box<Spanned<Expr>>),
}

/// Data for a universal match expression: `(| targets (pattern) result ... |)`
#[derive(Debug, Clone, PartialEq)]
pub struct MatchExprData {
    /// Match targets: `@Instance`, `[computed]`, etc.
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
/// Multi-value match has multiple patterns (one per target).
#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    /// One pattern per match target; single-value match has exactly one.
    pub patterns: Vec<Pattern>,
    pub body: Vec<Spanned<Expr>>,
    pub span: Span,
}

/// Pattern in a match arm.
#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    /// Variant name: `Fire`, `Some(@Sign)`
    Variant(String, Option<Box<Pattern>>),
    /// Binding inside variant: `@Type` captures the inner value
    Binding(String, Option<u32>),
    /// Struct destructure: `{Field1 Field2}`
    Destructure(Vec<String>),
    /// Literal integer (for ordinal matching)
    IntLit(i64),
    /// Literal bool: `True` / `False`
    BoolLit(bool),
    /// Wildcard: `_` matches any unmatched variant
    Wildcard,
    /// Or-pattern: `(Fire | Air)` matches either
    Or(Vec<Pattern>),
}
