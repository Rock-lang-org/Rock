use std::fmt::{self, Write};

use crate::ast::*;

use super::{write_language_item_member_marker, FormatContext, FormatNode};

impl FormatNode for TraitDecl {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        if let Some(marker) = &self.language_items.root {
            writeln!(f, "lang {}", marker.role)?;
            context.write_indent(f)?;
        }
        if self.exported {
            write!(f, "< ")?;
        }
        write!(f, "trait ")?;
        self.name.fmt_with(context, f)?;
        for (index, param) in self.generic_params.iter().enumerate() {
            write!(f, " ")?;
            let parenthesized = param.default.is_none()
                && param.kind.as_ref().is_some_and(|kind| kind.args.is_empty());
            if parenthesized {
                write!(f, "(")?;
            }
            param.fmt_with(context, f)?;
            if parenthesized {
                write!(f, ")")?;
            }
            if index + 1 < self.generic_params.len() {
                write!(f, ",")?;
            }
        }
        if let Some(for_) = &self.for_ {
            write!(f, " for ")?;
            let parenthesized = for_.kind.as_ref().is_some_and(|kind| kind.args.is_empty());
            if parenthesized {
                write!(f, "(")?;
            }
            for_.fmt_with(context, f)?;
            if parenthesized {
                write!(f, ")")?;
            }
        }
        if !self.where_clauses.is_empty() {
            write!(f, " where ")?;
            for (index, clause) in self.where_clauses.iter().enumerate() {
                if index > 0 {
                    write!(f, ", ")?;
                }
                clause.fmt_with(context, f)?;
            }
        }
        writeln!(f)?;

        context.increase_indent();
        let mut emitted_markers = vec![false; self.language_items.members.len()];
        for associated_type in &self.associated_types {
            write_language_item_member_marker(
                &self.language_items,
                LanguageItemMemberKind::AssociatedType,
                &associated_type.name.name,
                &mut emitted_markers,
                context,
                f,
            )?;
            context.write_indent(f)?;
            write!(f, "type ")?;
            let parenthesized = associated_type
                .kind
                .as_ref()
                .is_some_and(|kind| kind.args.is_empty());
            if parenthesized {
                write!(f, "(")?;
            }
            associated_type.name.fmt_with(context, f)?;
            if let Some(kind) = &associated_type.kind {
                if kind.args.is_empty() {
                    write!(f, ": ")?;
                    kind.constructor.fmt_with(context, f)?;
                } else {
                    for index in 0..kind.args.len() {
                        if index == 0 {
                            write!(f, " _")?;
                        } else {
                            write!(f, ", _")?;
                        }
                    }
                }
            }
            if parenthesized {
                write!(f, ")")?;
            }
            writeln!(f)?;
        }
        for member in members_in_source_order(&self.signatures, &self.methods) {
            write_language_item_member_marker(
                &self.language_items,
                LanguageItemMemberKind::Method,
                &member.name().name,
                &mut emitted_markers,
                context,
                f,
            )?;
            context.write_indent(f)?;
            member.fmt_with(context, f)?;
        }
        context.decrease_indent();

        Ok(())
    }
}

impl FormatNode for Impl {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        write!(f, "impl ")?;
        self.name.fmt_with(context, f)?;
        if let Some(for_) = &self.for_ {
            write!(f, " for ")?;
            for_.fmt_with(context, f)?;
        }
        if !self.where_clauses.is_empty() {
            write!(f, " where ")?;
            for (index, clause) in self.where_clauses.iter().enumerate() {
                if index > 0 {
                    write!(f, ", ")?;
                }
                clause.fmt_with(context, f)?;
            }
        }
        writeln!(f)?;

        context.increase_indent();
        for associated_type in &self.associated_types {
            context.write_indent(f)?;
            write!(f, "type ")?;
            let parenthesized = associated_type
                .kind
                .as_ref()
                .is_some_and(|kind| kind.args.is_empty());
            if parenthesized {
                write!(f, "(")?;
            }
            associated_type.name.fmt_with(context, f)?;
            if let Some(kind) = &associated_type.kind {
                if kind.args.is_empty() {
                    write!(f, ": ")?;
                    kind.constructor.fmt_with(context, f)?;
                } else {
                    for index in 0..kind.args.len() {
                        if index == 0 {
                            write!(f, " _")?;
                        } else {
                            write!(f, ", _")?;
                        }
                    }
                }
            }
            if parenthesized {
                write!(f, ")")?;
            }
            write!(f, " = ")?;
            associated_type.ty.fmt_with(context, f)?;
            writeln!(f)?;
        }
        for member in members_in_source_order(&self.signatures, &self.methods) {
            context.write_indent(f)?;
            member.fmt_with(context, f)?;
        }
        context.decrease_indent();

        Ok(())
    }
}

/// A trait or impl member ordered by its source span (a signature before its body).
enum Member<'a> {
    Signature(&'a FunctionSig),
    Method(&'a FunctionDecl),
    Const(ConstDecl),
}

impl Member<'_> {
    fn name(&self) -> &Ident {
        match self {
            Member::Signature(signature) => &signature.name,
            Member::Method(method) => &method.name,
            Member::Const(decl) => &decl.name,
        }
    }

    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        match self {
            Member::Signature(signature) => signature.fmt_with(context, f),
            Member::Method(method) => method.fmt_with(context, f),
            Member::Const(decl) => decl.fmt_with(context, f),
        }
    }
}

fn member_body<'a>(methods: &'a [(Ident, FunctionDecl)], name: &Ident) -> Option<&'a FunctionDecl> {
    methods
        .iter()
        .find(|(method_name, _)| method_name.name == name.name)
        .map(|(_, method)| method)
}

impl FormatNode for ConstDecl {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        if self.exported {
            write!(f, "< ")?;
        }
        write!(f, "const ")?;
        self.name.fmt_with(context, f)?;
        write!(f, ": ")?;
        self.ty.fmt_with(context, f)?;
        if let Some(value) = &self.value {
            write!(f, " = ")?;
            value.fmt_with(context, f)?;
        }
        writeln!(f)
    }
}

fn members_in_source_order<'a>(
    signatures: &'a [(Ident, FunctionSig)],
    methods: &'a [(Ident, FunctionDecl)],
) -> Vec<Member<'a>> {
    let mut members: Vec<_> = signatures
        .iter()
        .map(|(_, sig)| match ConstDecl::from_member(sig, member_body(methods, &sig.name)) {
            Some(decl) => Member::Const(decl),
            None => Member::Signature(sig),
        })
        .chain(
            methods
                .iter()
                // A const's body is printed with its signature.
                .filter(|(name, _)| !is_const_member_name(&name.name))
                .map(|(_, method)| Member::Method(method)),
        )
        .collect();
    members.sort_by_key(|member| {
        let name = member.name();
        let start = (name.span.start, matches!(member, Member::Method(_)));
        (start, name.name.clone())
    });
    members
}

impl FormatNode for Path {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        match self {
            Path::Ident(ident) => ident.fmt_with(context, f),
            Path::Type(ty) => ty.fmt_with(context, f),
        }
    }
}

impl FormatNode for IdentifierPath {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        for (i, ident) in self.path.iter().enumerate() {
            format_path_segment(ident, context, f)?;

            if i < self.path.len() - 1 {
                write!(f, "::")?;
            }
        }

        Ok(())
    }
}

impl FormatNode for TypePath {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        for (i, ident) in self.path.iter().enumerate() {
            format_path_segment(ident, context, f)?;

            if i < self.path.len() - 1 {
                write!(f, "::")?;
            }
        }

        Ok(())
    }
}

fn format_path_segment<W: Write>(
    segment: &IdentOrType,
    context: &mut FormatContext,
    f: &mut W,
) -> fmt::Result {
    let needs_parentheses = matches!(
        segment,
        IdentOrType::Type(
            ParseType::Application(_)
                | ParseType::Lambda(_)
                | ParseType::Function(_)
                | ParseType::Hole(_)
        )
    );
    if needs_parentheses {
        write!(f, "(")?;
    }
    segment.fmt_with(context, f)?;
    if needs_parentheses {
        write!(f, ")")?;
    }
    Ok(())
}

impl FormatNode for IdentOrType {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        match self {
            IdentOrType::Ident(ident) => ident.fmt_with(context, f),
            IdentOrType::Type(parse_type) => parse_type.fmt_with(context, f),
        }
    }
}

impl FormatNode for Ident {
    fn fmt_with<W: Write>(&self, _context: &mut FormatContext, f: &mut W) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}

impl FormatNode for ParseType {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        match self {
            ParseType::Function(types) => {
                let was_inside_fn_type_decl = context.inside_fn_type_decl;
                if was_inside_fn_type_decl {
                    write!(f, "(")?;
                } else {
                    context.inside_fn_type_decl = true;
                }

                for (i, inner) in types.iter().enumerate() {
                    let needs_parentheses = matches!(inner, ParseType::Lambda(_));
                    if needs_parentheses {
                        write!(f, "(")?;
                    }
                    inner.fmt_with(context, f)?;
                    if needs_parentheses {
                        write!(f, ")")?;
                    }

                    if i < types.len() - 1 {
                        write!(f, " -> ")?;
                    }
                }

                context.inside_fn_type_decl = was_inside_fn_type_decl;

                if was_inside_fn_type_decl {
                    write!(f, ")")?;
                }

                Ok(())
            }
            ParseType::Slice(inner) => {
                write!(f, "[")?;
                inner.fmt_with(context, f)?;
                write!(f, "]")
            }
            ParseType::Array { inner, len } => {
                write!(f, "[")?;
                inner.fmt_with(context, f)?;
                write!(f, "; {}]", len)
            }
            ParseType::Tuple(types) => {
                write!(f, "(")?;

                for (i, inner) in types.iter().enumerate() {
                    inner.fmt_with(context, f)?;

                    if i < types.len() - 1 {
                        write!(f, ", ")?;
                    }
                }

                write!(f, ")")
            }
            ParseType::Type(inner) => inner.fmt_with(context, f),
            ParseType::Application(application) => application.fmt_with(context, f),
            ParseType::Lambda(lambda) => lambda.fmt_with(context, f),
            ParseType::Hole(hole) => hole.fmt_with(context, f),
            ParseType::ConstValue { value, .. } => write!(f, "{value}"),
            ParseType::Associated { base, member } => {
                base.fmt_with(context, f)?;
                write!(f, "::")?;
                member.fmt_with(context, f)
            }
            ParseType::Reference { is_mut, pointee } => {
                if *is_mut {
                    write!(f, "&mut ")?;
                } else {
                    write!(f, "&")?;
                }

                pointee.fmt_with(context, f)
            }
            ParseType::Pointer(pointee) => {
                write!(f, "*")?;
                pointee.fmt_with(context, f)
            }
            ParseType::Unit(_) => write!(f, "()"),
        }
    }
}

impl FormatNode for ParseTypeInner {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        write!(f, "{}", self.name)?;

        for (i, generic) in self.generics.iter().enumerate() {
            write!(f, " ")?;
            // A generic argument with arguments of its own needs parentheses:
            // `Result (Result T, E), E`.
            let parenthesized = match generic {
                ParseType::Type(inner) => !inner.generics.is_empty(),
                ParseType::Application(_) | ParseType::Lambda(_) => true,
                ParseType::Function(_) => !context.inside_fn_type_decl,
                _ => false,
            };
            if parenthesized {
                write!(f, "(")?;
            }
            generic.fmt_with(context, f)?;
            if parenthesized {
                write!(f, ")")?;
            }

            if i < self.generics.len() - 1 {
                write!(f, ",")?;
            }
        }

        Ok(())
    }
}

impl FormatNode for GenericParamDecl {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        if self.default.is_some() {
            write!(f, "{{")?;
        }
        self.name.fmt_with(context, f)?;
        if let Some(kind) = &self.kind {
            if kind.args.is_empty() {
                write!(f, ": ")?;
                kind.constructor.fmt_with(context, f)?;
            } else {
                for (index, arg) in kind.args.iter().enumerate() {
                    write!(f, " ")?;
                    arg.fmt_with(context, f)?;
                    if index + 1 < kind.args.len() {
                        write!(f, ",")?;
                    }
                }
            }
        }
        if let Some(default) = &self.default {
            write!(f, " = ")?;
            default.fmt_with(context, f)?;
            write!(f, "}}")?;
        }
        Ok(())
    }
}

impl FormatNode for TypeApplication {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        let needs_parentheses = matches!(self.constructor.as_ref(), ParseType::Lambda(_))
            || (matches!(self.constructor.as_ref(), ParseType::Function(_))
                && !context.inside_fn_type_decl);
        if needs_parentheses {
            write!(f, "(")?;
        }
        self.constructor.fmt_with(context, f)?;
        if needs_parentheses {
            write!(f, ")")?;
        }
        for (index, arg) in self.args.iter().enumerate() {
            write!(f, " ")?;
            let arg_needs_parentheses =
                matches!(arg, ParseType::Application(_) | ParseType::Lambda(_))
                    || matches!(arg, ParseType::Type(inner) if !inner.generics.is_empty())
                    || (matches!(arg, ParseType::Function(_)) && !context.inside_fn_type_decl);
            if arg_needs_parentheses {
                write!(f, "(")?;
            }
            arg.fmt_with(context, f)?;
            if arg_needs_parentheses {
                write!(f, ")")?;
            }
            if index + 1 < self.args.len() {
                write!(f, ",")?;
            }
        }
        Ok(())
    }
}

impl FormatNode for TypeLambda {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        write!(f, "\\")?;
        for (index, param) in self.params.iter().enumerate() {
            if index > 0 {
                write!(f, ", ")?;
            }
            if param.kind.is_some() {
                write!(f, "(")?;
                param.fmt_with(context, f)?;
                write!(f, ")")?;
            } else {
                param.fmt_with(context, f)?;
            }
        }
        write!(f, " -> ")?;
        self.body.fmt_with(context, f)
    }
}

impl FormatNode for TypeHole {
    fn fmt_with<W: Write>(&self, _context: &mut FormatContext, f: &mut W) -> fmt::Result {
        write!(f, "_")
    }
}

impl FormatNode for WhereClause {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        self.subject.fmt_with(context, f)?;
        if let Some(trait_bound) = &self.trait_bound {
            write!(f, ": ")?;
            trait_bound.fmt_with(context, f)?;
        }
        Ok(())
    }
}

impl FormatNode for FunctionSig {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        let unsafe_prefix = if self.is_unsafe { "unsafe " } else { "" };
        let self_receiver = self
            .self_receiver
            .map(|mode| match mode {
                SelfReceiverMode::Shared => "@",
                SelfReceiverMode::Mut => "^@",
                SelfReceiverMode::Move => "~@",
            })
            .unwrap_or("");
        write!(f, "{}{}", unsafe_prefix, self_receiver)?;
        self.name.fmt_with(context, f)?;
        write!(f, " : ")?;
        self.sig.fmt_with(context, f)?;
        if !self.where_clauses.is_empty() {
            write!(f, " where ")?;
            for (index, clause) in self.where_clauses.iter().enumerate() {
                if index > 0 {
                    write!(f, ", ")?;
                }
                clause.subject.fmt_with(context, f)?;
                if let Some(trait_bound) = &clause.trait_bound {
                    write!(f, ": ")?;
                    trait_bound.fmt_with(context, f)?;
                }
            }
        }
        writeln!(f)
    }
}

impl FormatNode for FunctionDecl {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        let unsafe_prefix = if self.is_unsafe { "unsafe " } else { "" };
        let self_receiver = self
            .self_receiver
            .map(|mode| match mode {
                SelfReceiverMode::Shared => "@",
                SelfReceiverMode::Mut => "^@",
                SelfReceiverMode::Move => "~@",
            })
            .unwrap_or("");
        if self.exported {
            write!(f, "< ")?;
        }
        write!(f, "{}{}", unsafe_prefix, self_receiver)?;
        self.name.fmt_with(context, f)?;
        write!(f, " = ")?;
        self.lambda.fmt_with(context, f)?;
        writeln!(f)
    }
}

impl FormatNode for LambdaDecl {
    fn fmt_with<W: Write>(&self, context: &mut FormatContext, f: &mut W) -> fmt::Result {
        for (i, param) in self.parameters.iter().enumerate() {
            param.fmt_with(context, f)?;

            if i < self.parameters.len() - 1 {
                write!(f, ", ")?;
            }
        }

        if !self.parameters.is_empty() {
            write!(f, " ")?;
        }

        let arrow = match self.arrow_kind {
            LambdaArrowKind::Normal => "->",
            LambdaArrowKind::Unit => "!->",
            LambdaArrowKind::Curried => "~>",
        };

        write!(f, "{}", arrow)?;

        if self.body.statements.is_empty() || is_single_line_block(context, &self.body) {
            write!(f, " ")?;
        }

        display_block(context, &self.body, false, f)
    }
}

#[cfg(test)]
mod tests;

pub(super) fn display_block<W: Write>(
    context: &mut FormatContext,
    block: &Block,
    force_multiline: bool,
    f: &mut W,
) -> fmt::Result {
    // A statement that prints over several lines (an `if`, a `match`, a
    // loop) cannot follow `->`, `=>` or `then`: its continuation lines
    // would be indented relative to the wrong line.
    let mono_statement = !force_multiline
        && match block.statements.as_slice() {
            [] => true,
            [statement] => single_line(context, statement).is_some(),
            _ => false,
        };

    if !mono_statement {
        context.increase_indent();
        writeln!(f)?;
    }

    for (i, stmt) in block.statements.iter().enumerate() {
        if !mono_statement {
            context.write_indent(f)?;
        }

        stmt.fmt_with(context, f)?;

        if !mono_statement && i < block.statements.len() - 1 {
            writeln!(f)?;
        }
    }

    if !mono_statement {
        context.decrease_indent();
    }

    Ok(())
}

/// The statement's text when it fits on one line.
pub(super) fn single_line(context: &FormatContext, statement: &Statement) -> Option<String> {
    let mut text = String::new();
    statement
        .fmt_with(&mut context.clone(), &mut text)
        .expect("formatting into a String should not fail");
    (!text.contains('\n')).then_some(text)
}

/// Whether a block prints as one statement on one line.
pub(super) fn is_single_line_block(context: &FormatContext, block: &Block) -> bool {
    matches!(block.statements.as_slice(), [statement] if single_line(context, statement).is_some())
}
