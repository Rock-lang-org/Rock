use std::collections::HashMap;
use std::fmt;

use crate::collect::resolver::ResolverTables;
use crate::ids::{DefId, Idx};
use crate::types::{ArrayLen, AssociatedTypeKey, FunctionSafety, GenericParamId, Type};

pub struct TypeDisplay<'a> {
    ty: &'a Type,
}

pub fn display_type(ty: &Type) -> TypeDisplay<'_> {
    TypeDisplay { ty }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_type(self, f)
    }
}

#[derive(Debug, Clone, Default)]
pub struct TypeDisplayContext {
    definitions: HashMap<DefId, String>,
    generics: HashMap<GenericParamId, String>,
    associated_types: HashMap<AssociatedTypeKey, String>,
}

impl TypeDisplayContext {
    pub fn from_resolver(resolver: &ResolverTables) -> Self {
        Self {
            definitions: resolver.item_names_by_id.clone(),
            generics: HashMap::new(),
            associated_types: HashMap::new(),
        }
    }

    pub fn extend_resolver(&mut self, resolver: &ResolverTables) {
        self.definitions.extend(
            resolver
                .item_names_by_id
                .iter()
                .map(|(id, name)| (*id, name.clone())),
        );
    }

    pub fn extend_hir_program<P: crate::hir::HirPhase>(
        &mut self,
        program: &crate::hir::HirProgramFor<P>,
    ) {
        for function in program.functions.values() {
            self.extend_generic_params(&function.generic_params);
        }
        for structure in program.structs.values() {
            self.extend_generic_params(&structure.generic_params);
        }
        for enumeration in program.enums.values() {
            self.extend_generic_params(&enumeration.generic_params);
        }
        for trait_def in program.traits.values() {
            self.extend_generic_params(&trait_def.generic_params);
            if let Some(target) = &trait_def.target {
                self.insert_generic_name(target.id, target.name.clone());
            }
            for associated in &trait_def.associated_types {
                self.insert_associated_name(
                    AssociatedTypeKey {
                        owner: trait_def.id,
                        assoc_type_id: associated.id,
                    },
                    associated.name.clone(),
                );
            }
            for method in trait_def.methods.values() {
                self.extend_generic_params(&method.generic_params);
            }
            for signature in trait_def.signatures.values() {
                self.extend_generic_params(&signature.generic_params);
            }
        }
        for impl_def in program.impls.values() {
            self.extend_generic_params(&impl_def.type_generics);
            self.extend_generic_params(&impl_def.trait_generics);
            for associated in &impl_def.associated_types {
                self.insert_associated_name(
                    AssociatedTypeKey {
                        owner: impl_def.id,
                        assoc_type_id: associated.id,
                    },
                    associated.name.clone(),
                );
            }
            for method in impl_def.methods.values() {
                self.extend_generic_params(&method.generic_params);
            }
        }
        for alias in program.type_aliases.values() {
            self.extend_generic_params(&alias.generic_params);
        }
    }

    /// Names every struct and enum of `program`, including dependency types.
    pub fn extend_nominal_names<P: crate::hir::HirPhase>(
        &mut self,
        program: &crate::hir::HirProgramFor<P>,
    ) {
        for structure in program.structs.values() {
            self.insert_definition_name(structure.id, structure.name.clone());
        }
        for enumeration in program.enums.values() {
            self.insert_definition_name(enumeration.id, enumeration.name.clone());
        }
    }

    fn extend_generic_params(&mut self, params: &[crate::types::GenericParamDecl]) {
        for generic in params {
            self.insert_generic_name(generic.id, generic.name.clone());
        }
    }

    pub fn insert_definition_name(&mut self, id: DefId, name: impl Into<String>) {
        self.definitions.insert(id, name.into());
    }

    pub fn insert_generic_name(&mut self, id: GenericParamId, name: impl Into<String>) {
        self.generics.insert(id, name.into());
    }

    pub fn insert_generic_names(&mut self, params: &[crate::types::GenericParamDecl]) {
        for param in params {
            self.insert_generic_name(param.id, param.name.clone());
        }
    }

    pub fn insert_associated_name(&mut self, id: AssociatedTypeKey, name: impl Into<String>) {
        self.associated_types.insert(id, name.into());
    }

    pub fn definition_name(&self, id: DefId) -> Option<&str> {
        self.definitions.get(&id).map(String::as_str)
    }

    /// The final path segment (`JoinHandle` for `std::concurrency::thread::JoinHandle`),
    /// or the full path when another known definition shares that segment.
    fn short_definition_name(&self, id: DefId) -> Option<&str> {
        let full = self.definitions.get(&id)?;
        let short = last_segment(full);
        let ambiguous = self
            .definitions
            .iter()
            .any(|(other, name)| *other != id && name != full && last_segment(name) == short);
        Some(if ambiguous { full } else { short })
    }
}

fn last_segment(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path)
}

/// User-facing name of a resolved item path: diagnostics name `drop_in_place`,
/// `File` or `Eq`, not their module paths.
pub fn short_item_name(path: &str) -> &str {
    last_segment(path)
}

impl TypeDisplayContext {}

pub struct UserTypeDisplay<'a> {
    ty: &'a Type,
    context: &'a TypeDisplayContext,
}

pub fn display_type_with_context<'a>(
    ty: &'a Type,
    context: &'a TypeDisplayContext,
) -> UserTypeDisplay<'a> {
    UserTypeDisplay { ty, context }
}

pub fn write_type(ty: &Type, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match ty {
        Type::I8 => write!(f, "I8"),
        Type::I16 => write!(f, "I16"),
        Type::I32 => write!(f, "I32"),
        Type::I64 => write!(f, "I64"),
        Type::U8 => write!(f, "U8"),
        Type::U16 => write!(f, "U16"),
        Type::U32 => write!(f, "U32"),
        Type::U64 => write!(f, "U64"),
        Type::F32 => write!(f, "F32"),
        Type::F64 => write!(f, "F64"),
        Type::Bool => write!(f, "Bool"),
        Type::Str => write!(f, "Str"),
        Type::Char => write!(f, "Char"),
        Type::Unit => write!(f, "()"),
        Type::Never => write!(f, "!"),
        Type::ConstValue(n) => write!(f, "{n}"),
        Type::ConstItem(id) => write!(f, "const#{}::{}", id.crate_id.0, id.local.0),
        Type::Slice(inner) => write!(f, "[{}]", display_type(inner)),
        Type::Array(inner, len) => {
            write!(f, "[{}; ", display_type(inner))?;
            match len {
                ArrayLen::Value(n) => write!(f, "{n}")?,
                ArrayLen::Const(id) => write!(f, "const#{}::{}", id.crate_id.0, id.local.0)?,
                ArrayLen::Param(param) => write!(
                    f,
                    "generic#{}::{}.{}",
                    param.owner.crate_id.0, param.owner.local.0, param.index
                )?,
                ArrayLen::Var(id) => write!(f, "?T{}", id.raw())?,
                ArrayLen::Bound { depth, index } => write!(f, "^{depth}.{index}")?,
                ArrayLen::Error => write!(f, "_")?,
            }
            write!(f, "]")
        }
        Type::Tuple(elems) => {
            write!(f, "(")?;
            for (index, elem) in elems.iter().enumerate() {
                if index > 0 {
                    write!(f, ", ")?;
                }
                write!(f, "{}", display_type(elem))?;
            }
            write!(f, ")")
        }
        Type::Function {
            params,
            ret,
            safety,
            ..
        } => {
            if matches!(safety, FunctionSafety::Unsafe) {
                write!(f, "unsafe ")?;
            }
            for (index, arg) in params.iter().enumerate() {
                if index > 0 {
                    write!(f, " -> ")?;
                }
                write!(f, "{}", display_type(arg))?;
            }
            if !params.is_empty() {
                write!(f, " -> ")?;
            }
            write!(f, "{}", display_type(ret))
        }
        Type::Struct { id, args } => {
            write!(f, "struct#{}::{}", id.crate_id.0, id.local.0)?;
            write_type_args(args, f)
        }
        Type::Enum { id, args } => {
            write!(f, "enum#{}::{}", id.crate_id.0, id.local.0)?;
            write_type_args(args, f)
        }
        Type::Reference { mutable, inner } => {
            if *mutable {
                write!(f, "&mut {}", display_type(inner))
            } else {
                write!(f, "&{}", display_type(inner))
            }
        }
        Type::Pointer(inner) => write!(f, "*{}", display_type(inner)),
        Type::TypeVar(id) => write!(f, "?T{}", id.raw()),
        Type::Generic(param) => write!(
            f,
            "generic#{}::{}.{}",
            param.owner.crate_id.0, param.owner.local.0, param.index
        ),
        Type::Projection {
            ty,
            trait_id,
            assoc_type,
            trait_args,
        } => {
            write!(
                f,
                "<{} as trait#{}::{}",
                display_type(ty),
                trait_id.crate_id.0,
                trait_id.local.0
            )?;
            write_type_args(trait_args, f)?;
            write!(
                f,
                ">::assoc#{}::{}.{}",
                assoc_type.owner.crate_id.0, assoc_type.owner.local.0, assoc_type.assoc_type_id.0
            )
        }
        Type::Constructor { id, flavor } => write!(
            f,
            "constructor[{flavor:?}]#{}::{}",
            id.crate_id.0, id.local.0
        ),
        Type::Apply { constructor, args } => {
            write!(f, "{}", display_type(constructor))?;
            write_type_args(args, f)
        }
        Type::Lambda { params, body } => {
            write!(f, "\\")?;
            for (index, kind) in params.iter().enumerate() {
                if index > 0 {
                    write!(f, ", ")?;
                }
                write!(f, "{kind}")?;
            }
            write!(f, " -> {}", display_type(body))
        }
        Type::BoundVar { depth, index, kind } => write!(f, "^{depth}.{index}:{kind}"),
        Type::Error => write!(f, "<error>"),
    }
}

fn write_type_args(args: &[Type], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if args.is_empty() {
        return Ok(());
    }

    write!(f, "<")?;
    for (index, arg) in args.iter().enumerate() {
        if index > 0 {
            write!(f, ", ")?;
        }
        write!(f, "{}", display_type(arg))?;
    }
    write!(f, ">")
}

impl fmt::Display for TypeDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_type(self.ty, f)
    }
}

impl fmt::Display for UserTypeDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_user_type(self.ty, self.context, f)
    }
}

fn write_user_type(
    ty: &Type,
    context: &TypeDisplayContext,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    match ty {
        Type::I8 => write!(f, "I8"),
        Type::I16 => write!(f, "I16"),
        Type::I32 => write!(f, "I32"),
        Type::I64 => write!(f, "I64"),
        Type::U8 => write!(f, "U8"),
        Type::U16 => write!(f, "U16"),
        Type::U32 => write!(f, "U32"),
        Type::U64 => write!(f, "U64"),
        Type::F32 => write!(f, "F32"),
        Type::F64 => write!(f, "F64"),
        Type::Bool => write!(f, "Bool"),
        Type::Str => write!(f, "Str"),
        Type::Char => write!(f, "Char"),
        Type::Unit => write!(f, "()"),
        Type::Never => write!(f, "!"),
        Type::ConstValue(n) => write!(f, "{n}"),
        Type::ConstItem(_) => write!(f, "_"),
        Type::Slice(inner) => {
            write!(f, "[")?;
            write_user_type(inner, context, f)?;
            write!(f, "]")
        }
        Type::Array(inner, len) => {
            write!(f, "[")?;
            write_user_type(inner, context, f)?;
            match len {
                ArrayLen::Value(n) => write!(f, "; {n}]"),
                ArrayLen::Param(param) => write!(
                    f,
                    "; {}]",
                    context
                        .generics
                        .get(param)
                        .map(String::as_str)
                        .unwrap_or("_")
                ),
                ArrayLen::Var(_)
                | ArrayLen::Const(_)
                | ArrayLen::Bound { .. }
                | ArrayLen::Error => write!(f, "; _]"),
            }
        }
        Type::Tuple(elements) => {
            write!(f, "(")?;
            write_user_type_list(elements, context, f)?;
            write!(f, ")")
        }
        Type::Function {
            params,
            ret,
            safety,
            ..
        } => {
            if matches!(safety, FunctionSafety::Unsafe) {
                write!(f, "unsafe ")?;
            }
            // `() -> R` keeps a nullary function distinct from its result, and a
            // function-typed parameter is grouped: `(A -> B) -> C`.
            if params.is_empty() {
                write!(f, "() -> ")?;
            }
            for param in params {
                write_grouped_function(param, context, f)?;
                write!(f, " -> ")?;
            }
            write_user_type(ret, context, f)
        }
        Type::Struct { id, args } | Type::Enum { id, args } => {
            write!(
                f,
                "{}",
                context
                    .short_definition_name(*id)
                    .unwrap_or("<unknown type>")
            )?;
            write_user_type_args(args, context, f)
        }
        Type::Reference { mutable, inner } => {
            if *mutable {
                write!(f, "&mut ")?;
            } else {
                write!(f, "&")?;
            }
            write_grouped_function(inner, context, f)
        }
        Type::Pointer(inner) => {
            write!(f, "*")?;
            write_grouped_function(inner, context, f)
        }
        Type::TypeVar(_) | Type::Error => write!(f, "_"),
        Type::Generic(param) => write!(
            f,
            "{}",
            context
                .generics
                .get(param)
                .map(String::as_str)
                .unwrap_or("_")
        ),
        Type::Projection {
            ty,
            trait_id,
            assoc_type,
            trait_args,
        } => {
            write!(f, "<")?;
            write_user_type(ty, context, f)?;
            write!(
                f,
                " as {}",
                context
                    .short_definition_name(*trait_id)
                    .unwrap_or("<unknown trait>")
            )?;
            write_user_type_args(trait_args, context, f)?;
            write!(
                f,
                ">::{}",
                context
                    .associated_types
                    .get(assoc_type)
                    .map(String::as_str)
                    .unwrap_or("<unknown associated type>")
            )
        }
        Type::Constructor { id, .. } => {
            write!(
                f,
                "{}",
                context
                    .short_definition_name(*id)
                    .unwrap_or("<unknown type>")
            )
        }
        // A constructor section applied to its arguments reads as the applied
        // type: `(Result _, E) I64` is `Result I64, E`.
        Type::Apply { constructor, args } => {
            match crate::type_services::normalize::apply_type_lambda(constructor, args) {
                Some(applied) => write_user_type(&applied, context, f),
                // A section that cannot take these arguments stays grouped:
                // `(Result _, E) I64, Bool`, not `Result _, E I64, Bool`.
                None if matches!(constructor.as_ref(), Type::Lambda { .. }) => {
                    write!(f, "(")?;
                    write_user_type(constructor, context, f)?;
                    write!(f, ")")?;
                    write_user_type_args(args, context, f)
                }
                None => {
                    write_user_type(constructor, context, f)?;
                    write_user_type_args(args, context, f)
                }
            }
        }
        // A section is written as in source, its holes as `_`: `Result _, E`.
        Type::Lambda { body, .. } => write_user_type(body, context, f),
        Type::BoundVar { .. } => write!(f, "_"),
    }
}

fn write_grouped_function(
    ty: &Type,
    context: &TypeDisplayContext,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    if matches!(ty, Type::Function { .. }) {
        write!(f, "(")?;
        write_user_type(ty, context, f)?;
        write!(f, ")")
    } else {
        write_user_type(ty, context, f)
    }
}

fn write_user_type_args(
    args: &[Type],
    context: &TypeDisplayContext,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    if args.is_empty() {
        return Ok(());
    }
    write!(f, " ")?;
    for (index, arg) in args.iter().enumerate() {
        if index > 0 {
            write!(f, ", ")?;
        }
        // `Result (JoinHandle I64), E`: an applied or function argument is
        // grouped, as in source syntax, so its own arguments stay attached.
        let grouped = match arg {
            Type::Struct { args, .. } | Type::Enum { args, .. } | Type::Apply { args, .. } => {
                !args.is_empty()
            }
            Type::Function { .. } | Type::Lambda { .. } => true,
            _ => false,
        };
        if grouped {
            write!(f, "(")?;
        }
        write_user_type(arg, context, f)?;
        if grouped {
            write!(f, ")")?;
        }
    }
    Ok(())
}

fn write_user_type_list(
    types: &[Type],
    context: &TypeDisplayContext,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    for (index, ty) in types.iter().enumerate() {
        if index > 0 {
            write!(f, ", ")?;
        }
        write_user_type(ty, context, f)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
