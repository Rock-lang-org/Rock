use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{
    language_items::LanguageItemRole,
    lexer::{Span, Token},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub module: Module,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModuleDecl(pub Module);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Module {
    pub name: Option<Ident>,
    pub top_levels: Vec<TopLevel>,
    pub is_inline: bool,
    pub filepath: Option<PathBuf>,
}

impl Module {
    pub fn top_level_from_ident(&self, ident: &str) -> Option<&TopLevel> {
        self.top_levels
            .iter()
            .find(|tl| tl.get_ident().map(|i| i == ident).unwrap_or(false))
    }

    pub fn has_macro_invoc(&self) -> bool {
        self.top_levels.iter().any(|tl| match &tl {
            TopLevel::MacroInvoc(_) => true,
            _ => false,
        })
    }
}

// Used to parse the first module without a name
#[derive(Clone, Serialize, Deserialize)]
pub struct ModuleInner {
    pub top_levels: Vec<TopLevel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TopLevel {
    Module(ModuleDecl),
    Mod(Ident, bool), // mod name; - loads a .rk file (bool = exported)
    Import(Path),
    GlobImport(Vec<String>, Span), // > module::path::* - import all exported items; span = written path
    Export(Path),
    GlobExport(Vec<String>), // < module::path::* — re-export all items from a module
    Extern(FunctionSig),
    InfixOperator(u8, Operator),
    MacroDecl(MacroDecl),
    MacroInvoc(MacroInvoc),
    FunctionSig(FunctionSig),
    FunctionDecl(FunctionDecl),
    StructDecl(StructDecl),
    TraitDecl(TraitDecl),
    EnumDecl(EnumDecl),
    Impl(Impl),
    NewType(ParseTypeInner, Vec<GenericParamDecl>, ParseType),
    ConstDecl(ConstDecl),
}

impl TopLevel {
    pub fn get_ident(&self) -> Option<&String> {
        match self {
            TopLevel::FunctionDecl(fd) => Some(&fd.name.name),
            TopLevel::StructDecl(sd) => Some(&sd.name.name),
            TopLevel::TraitDecl(td) => Some(&td.name.name),
            TopLevel::EnumDecl(ed) => Some(&ed.name.name),
            TopLevel::Impl(i) => i.name.named_inner().map(|name| &name.name),
            TopLevel::MacroDecl(md) => Some(&md.name.name),
            TopLevel::MacroInvoc(mi) => Some(&mi.name.name),
            TopLevel::FunctionSig(fs) => Some(&fs.name.name),
            TopLevel::NewType(nt, _, _) => Some(&nt.name),
            TopLevel::ConstDecl(decl) => Some(&decl.name.name),
            _ => None,
        }
    }
}

/// `const NAME: Type = value`, at the top level, in an impl or in a trait.
///
/// Later phases treat a const as a zero-argument function whose uses are
/// replaced by its compile-time value, so the item system (ids, imports,
/// exports, artifacts) needs no separate const namespace. `function_sig` and
/// `function_decl` give that view; `value` is `None` only for a trait const
/// without a default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConstDecl {
    pub name: Ident,
    pub ty: ParseType,
    pub value: Option<Expression>,
    pub exported: bool,
    /// The `const` keyword.
    pub span: Span,
}

/// Whether an impl or trait member named `name` is a const.
///
/// Member functions are lowercase identifier tokens, so only consts, which
/// the parser stores as members (see `ConstDecl`), start with an uppercase
/// letter.
pub fn is_const_member_name(name: &str) -> bool {
    name.starts_with(|ch: char| ch.is_ascii_uppercase())
}

impl ConstDecl {
    /// Rebuilds the const written as an impl or trait member from its stored
    /// signature and optional body.
    pub fn from_member(signature: &FunctionSig, body: Option<&FunctionDecl>) -> Option<Self> {
        if !is_const_member_name(&signature.name.name) {
            return None;
        }
        let value = match body {
            Some(body) => match body.lambda.body.statements.as_slice() {
                [Statement::Expression(value)] => Some(value.clone()),
                _ => return None,
            },
            None => None,
        };
        Some(Self {
            name: signature.name.clone(),
            ty: signature.sig.clone(),
            value,
            exported: false,
            span: signature.name.span.clone(),
        })
    }

    pub fn function_sig(&self) -> FunctionSig {
        FunctionSig {
            name: self.name.clone(),
            sig: self.ty.clone(),
            where_clauses: Vec::new(),
            self_receiver: None,
            is_unsafe: false,
            exported: self.exported,
            link_name: None,
        }
    }

    pub fn function_decl(&self) -> Option<FunctionDecl> {
        let value = self.value.clone()?;
        Some(FunctionDecl {
            name: self.name.clone(),
            lambda: LambdaDecl {
                parameters: Vec::new(),
                body: Block {
                    statements: vec![Statement::Expression(value)],
                },
                arrow_kind: LambdaArrowKind::Normal,
                span: self.name.span.clone(),
            },
            self_receiver: None,
            is_unsafe: false,
            exported: self.exported,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructDecl {
    pub name: ParseTypeInner,
    pub generic_params: Vec<GenericParamDecl>,
    pub fields: Vec<StructDeclField>,
    pub exported: bool,
    pub language_item: Option<LanguageItemMarker>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructDeclField {
    pub name: Ident,
    pub ty: ParseType,
    pub public: bool,
    pub default: Option<Expression>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraitDecl {
    pub name: ParseTypeInner,
    pub generic_params: Vec<GenericParamDecl>,
    pub for_: Option<GenericParamDecl>,
    pub where_clauses: Vec<WhereClause>,
    pub associated_types: Vec<AssociatedTypeDecl>,
    pub methods: Vec<(Ident, FunctionDecl)>,
    pub signatures: Vec<(Ident, FunctionSig)>,
    pub exported: bool,
    pub language_items: LanguageItemAnnotations,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssociatedTypeDecl {
    pub name: Ident,
    pub kind: Option<TypeApplication>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnumDecl {
    pub name: ParseTypeInner,
    pub generic_params: Vec<GenericParamDecl>,
    pub variants: Vec<EnumVariant>,
    pub exported: bool,
    pub language_items: LanguageItemAnnotations,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LanguageItemMarker {
    pub role: LanguageItemRole,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanguageItemMemberKind {
    AssociatedType,
    Method,
    Variant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LanguageItemMemberMarker {
    pub marker: LanguageItemMarker,
    pub kind: LanguageItemMemberKind,
    pub member_name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LanguageItemAnnotations {
    pub root: Option<LanguageItemMarker>,
    pub members: Vec<LanguageItemMemberMarker>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnumVariant {
    pub name: ParseTypeInner,
    pub fields: NamedFieldsOrTypesList,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NamedFieldsOrTypesList {
    NamedFields(Vec<StructDeclField>),
    TypesList(Vec<ParseType>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Impl {
    pub name: ParseType,
    pub for_: Option<ParseType>,
    pub associated_types: Vec<AssociatedTypeDef>,
    pub methods: Vec<(Ident, FunctionDecl)>,
    pub signatures: Vec<(Ident, FunctionSig)>,
    /// Where clauses for trait bounds, e.g., `where T: Show`
    pub where_clauses: Vec<WhereClause>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssociatedTypeDef {
    pub name: Ident,
    pub kind: Option<TypeApplication>,
    pub ty: ParseType,
}

/// A where clause constraining a type parameter, e.g., `T: Show`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WhereClause {
    pub subject: ParseType,
    pub trait_bound: Option<ParseType>,
}

/// The length written in an array type: `[T; 4]` or `[T; N]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ParseArrayLen {
    Literal(u64),
    /// A name that must resolve to a `usize` const generic parameter.
    Param(Ident),
}

impl std::fmt::Display for ParseArrayLen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseArrayLen::Literal(n) => write!(f, "{n}"),
            ParseArrayLen::Param(ident) => write!(f, "{}", ident.name),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ParseType {
    Function(Vec<ParseType>),
    Type(ParseTypeInner),
    Application(TypeApplication),
    Lambda(TypeLambda),
    Hole(TypeHole),
    /// A literal `usize` type argument: the `3` in `Buf I64, 3`.
    ConstValue {
        value: u64,
        span: Span,
    },
    Associated {
        base: ParseTypeInner,
        member: Ident,
    },
    Slice(Box<ParseType>),
    Array {
        inner: Box<ParseType>,
        len: ParseArrayLen,
    },
    Tuple(Vec<ParseType>),
    Reference {
        is_mut: bool,
        pointee: Box<ParseType>,
    },
    Pointer(Box<ParseType>),
    Unit(Span),
}

impl ParseType {
    pub fn named_inner(&self) -> Option<&ParseTypeInner> {
        match self {
            ParseType::Type(inner) => Some(inner),
            ParseType::Application(application) => application.constructor.named_inner(),
            _ => None,
        }
    }

    pub fn span(&self) -> Span {
        match self {
            ParseType::Type(inner) => inner.span.clone(),
            ParseType::Application(application) => application.span.clone(),
            ParseType::Lambda(lambda) => lambda.span.clone(),
            ParseType::Hole(hole) => hole.span.clone(),
            ParseType::ConstValue { span, .. } => span.clone(),
            ParseType::Associated { base, member } => Span::new(
                base.span.file_path.clone(),
                base.span.start,
                member.span.end,
            ),
            ParseType::Slice(inner)
            | ParseType::Array { inner, .. }
            | ParseType::Reference { pointee: inner, .. }
            | ParseType::Pointer(inner) => inner.span(),
            ParseType::Tuple(types) | ParseType::Function(types) => types
                .first()
                .expect("compound parse type must retain a source element")
                .span(),
            ParseType::Unit(span) => span.clone(),
        }
    }

    /// Get the type name as a string for use in method lookups
    pub fn type_name(&self) -> String {
        match self {
            ParseType::Type(inner) => inner.name.clone(),
            ParseType::Application(application) => application.constructor.type_name(),
            ParseType::Lambda(_) => "<type lambda>".to_string(),
            ParseType::Hole(_) => "_".to_string(),
            ParseType::ConstValue { value, .. } => value.to_string(),
            ParseType::Associated { base, member } => format!("{}::{}", base.name, member.name),
            ParseType::Reference { is_mut, pointee } => {
                if *is_mut {
                    format!("&mut {}", pointee.type_name())
                } else {
                    format!("&{}", pointee.type_name())
                }
            }
            ParseType::Pointer(inner) => format!("*{}", inner.type_name()),
            ParseType::Slice(inner) => format!("[{}]", inner.type_name()),
            ParseType::Array { inner, len } => format!("[{}; {}]", inner.type_name(), len),
            ParseType::Tuple(elems) => {
                let inner: Vec<String> = elems.iter().map(|e| e.type_name()).collect();
                format!("({})", inner.join(", "))
            }
            ParseType::Function(args) => args
                .iter()
                .map(|a| a.type_name())
                .collect::<Vec<_>>()
                .join(" -> "),
            ParseType::Unit(_) => "()".to_string(),
        }
    }

    /// Get the generics for this type (only meaningful for ParseType::Type)
    pub fn generics(&self) -> &[ParseType] {
        match self {
            ParseType::Type(inner) => &inner.generics,
            ParseType::Application(application) => &application.args,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParseTypeInner {
    pub name: String,
    pub generics: Vec<ParseType>,
    pub span: Span,
}

/// A generic binder introduced by a declaration or explicit type lambda.
///
/// `kind` is syntax only: its application contains the source holes that make
/// a constructor binder explicit, but no kind is inferred here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GenericParamDecl {
    pub default: Option<Box<ParseType>>,
    pub name: Ident,
    pub kind: Option<TypeApplication>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypeApplication {
    pub constructor: Box<ParseType>,
    pub args: Vec<ParseType>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypeLambda {
    pub params: Vec<GenericParamDecl>,
    pub body: Box<ParseType>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypeHole {
    pub span: Span,
}

#[derive(Debug, PartialEq, Clone, Serialize, Deserialize)]
pub struct MacroDecl {
    pub name: Ident,
    pub entries: Vec<MacroEntry>,
    /// Declared with `< macro`: recorded in the crate artifact for dependents.
    pub exported: bool,
}

#[derive(Debug, PartialEq, Clone, Serialize, Deserialize)]
pub struct MacroEntry {
    pub defs: Vec<MacroFragment>,
    pub body: Vec<MacroFragment>,
}

#[derive(Debug, PartialEq, Clone, Serialize, Deserialize)]
pub enum MacroFragment {
    Ident(Ident),
    Expr(Ident),
    Type(Ident),
    Token(Token),
    Repetition(Vec<MacroFragment>),
}

#[derive(Debug, PartialEq, Clone, Serialize, Deserialize)]
pub struct MacroInvoc {
    pub name: Ident,
    pub args: Vec<Token>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionSig {
    pub name: Ident,
    pub sig: ParseType,
    pub where_clauses: Vec<WhereClause>,
    pub self_receiver: Option<SelfReceiverMode>,
    pub is_unsafe: bool,
    pub exported: bool,
    /// Foreign symbol for an `extern "Symbol" name: ...` declaration whose C
    /// name is not a valid Rock function name; `None` links by `name`.
    #[serde(default)]
    pub link_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionDecl {
    pub name: Ident,
    pub lambda: LambdaDecl,
    pub self_receiver: Option<SelfReceiverMode>,
    pub is_unsafe: bool,
    pub exported: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelfReceiverMode {
    Shared,
    Mut,
    Move,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LambdaArrowKind {
    Normal,
    Unit,
    Curried,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LambdaDecl {
    pub parameters: Vec<Pattern>,
    pub body: Block,
    pub arrow_kind: LambdaArrowKind,
    /// Span of the lambda introducer arrow (or the preserved shorthand span).
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub statements: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Statement {
    Assignment(Assignment),
    Expression(Expression),
    /// The span covers the `return` keyword, so a valueless return can still
    /// be reported.
    Return(Option<Expression>, Span),
    Continue(Option<Expression>),
    Break(Option<Expression>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AssignmentLHS {
    Expression(UnaryExpr),
    Pattern {
        pattern: Pattern,
        type_annotation: Option<ParseType>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assignment {
    pub lhs: AssignmentLHS,
    pub rhs: Expression,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Expression {
    BinopExpr(UnaryExpr, Operator, Box<Expression>),
    UnaryExpr(UnaryExpr),
    CastExpr(Box<Expression>, ParseType),
    Range(RangeExpr),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RangeExpr {
    pub start: Option<Box<Expression>>,
    pub end: Option<Box<Expression>>,
    pub inclusive: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UnaryExpr {
    PrimaryExpr(PrimaryExpr),
    UnaryExpr(Operator, Box<UnaryExpr>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrimaryExpr {
    pub operand: Operand,
    pub secondaries: Option<Vec<SecondaryExpr>>,
    pub type_annotation: Option<ParseType>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Operand {
    Literal(Literal),
    Ident(IdentifierPath),
    CallHole(Span),
    /// Ident prefixed with a @ are desugared to self.ident
    SelfIdent(Ident),
    Instance(Instance),
    LambdaDecl(LambdaDecl),
    Tuple(Tuple),
    NativeOperator(NativeOperator),
    If(Box<If>),
    Match(Box<Match>),
    Loop(Box<Loop>),
    Unsafe(Block, Span),
    Expression(Box<Expression>), // parenthesis
    /// `%name tokens...` in expression position; replaced during macro expansion.
    MacroInvoc(MacroInvoc),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Match {
    pub expr: Expression,
    pub arms: Vec<MatchArm>,
    /// Original parser sugar for formatting only; semantic visitors use the expanded arms.
    #[serde(skip)]
    pub do_syntax: Option<Vec<DoStatement>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DoStatement {
    Bind(Pattern, Expression, Span),
    Statement(Statement, Span),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub condition: Option<Expression>,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub binding: Option<Ident>,
    pub kind: PatternKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PatternKind {
    Ident(IdentPattern),
    Literal(Literal),
    Tuple(Vec<Pattern>),
    Array(Vec<ArrayPattern>),
    Instance(InstancePattern),
    Nested(Box<Pattern>), // parenthesis
    Wildcard,
    Reference {
        pattern: Box<Pattern>,
        mutable: bool,
    }, // &pattern or &mut pattern
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ArrayPattern {
    Pattern(Pattern),
    Rest(IdentPattern),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdentPattern {
    pub name: Ident,
    pub mut_: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstancePattern {
    pub name: TypePath,
    pub args: FieldsPatternOrArgumentsPattern,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FieldsPatternOrArgumentsPattern {
    Fields(Vec<FieldPattern>),
    Arguments(Vec<Pattern>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldPattern {
    pub name: Ident,
    pub pattern: Pattern,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tuple {
    pub elements: Vec<Expression>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativeOperator {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct If {
    pub condition: Condition,
    pub then: Block,
    pub else_: Option<Else>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    pub pattern: Option<Pattern>,
    pub expression: Expression,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Else {
    If(Box<If>),
    Block(Block),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Loop {
    While(Condition, Block, Span),
    For(Pattern, Expression, Block, Span),
    Loop(Block, Span),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    pub name: TypePath,
    pub fields: Vec<(Ident, Expression)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IdentOrType {
    Ident(Ident),
    Type(ParseType),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Path {
    Ident(IdentifierPath),
    Type(TypePath),
}

impl Path {
    /// The path's segments, whichever kind of path it is.
    pub fn segments(&self) -> &[IdentOrType] {
        match self {
            Path::Ident(path) => &path.path,
            Path::Type(path) => &path.path,
        }
    }

    /// From the first segment's start to the last segment's end.
    pub fn span(&self) -> Option<Span> {
        let segment_span = |segment: &IdentOrType| match segment {
            IdentOrType::Ident(ident) => ident.span.clone(),
            IdentOrType::Type(ty) => ty.span(),
        };
        let first = segment_span(self.segments().first()?);
        let last = segment_span(self.segments().last()?);
        Some(Span::new(first.file_path, first.start, last.end))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdentifierPath {
    pub path: Vec<IdentOrType>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypePath {
    pub path: Vec<IdentOrType>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Literal {
    pub kind: LiteralKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LiteralKind {
    Bool(bool),
    Number(u64),
    Float(f64),
    Array(Array),
    ArrayRepeat {
        value: Box<Expression>,
        len: ParseArrayLen,
    },
    String(String),
    Char(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Array {
    pub elements: Vec<Expression>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IdentOrNumber {
    Ident(Ident),
    Number(u64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SecondaryExpr {
    Arguments(Vec<Argument>),
    Indice(Box<Expression>), // Boxing here to keep the enum size low
    Dot(IdentOrNumber),
    Interogation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Argument {
    pub arg: Expression,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

impl PartialEq for Ident {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for Ident {}

impl std::hash::Hash for Ident {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl PartialOrd for Ident {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.name.cmp(&other.name))
    }
}

impl Ord for Ident {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.name.cmp(&other.name)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Number {
    pub value: String,
    pub span: Span,
}

impl PartialEq for Number {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl Eq for Number {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Operator {
    pub value: String,
    pub span: Span,
}

impl PartialEq for Operator {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl Eq for Operator {}

#[cfg(test)]
mod tests;
