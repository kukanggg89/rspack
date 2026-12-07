use rspack_cacheable::cacheable;
use rspack_core::EvaluatedInlinableValue;
use rspack_util::swc::AstSubRangeExt;
use swc_next_ecma_ast::{
  BindingIdentifier, BindingPattern, BindingPatternData, Expr, ExprData, GetSpan, ScopeId,
  VariableDeclaration, VariableDeclarator, VariableKind,
};
use swc_next_ecma_semantic::scope::ScopeKind;

use super::JavascriptParserPlugin;
use crate::{
  Atom,
  utils::eval::{
    BasicEvaluatedExpression, ConstBinding, evaluate_to_boolean, evaluate_to_null,
    evaluate_to_number, evaluate_to_string, evaluate_to_undefined,
  },
  visitors::{JavascriptParser, TagInfoData, scope_info::VariableInfoFlags},
};

pub const INLINABLE_CONST_TAG: &str = "inlinable const";
const MAX_TREE_SHAKING_CONST_STRING_LEN: usize = 256;

#[derive(Debug, Clone)]
pub struct ConstValueData {
  pub value: Option<EvaluatedInlinableValue>,
  scope: Option<ScopeId>,
  init_end: u32,
}

#[cacheable]
#[derive(Debug, Clone)]
pub enum ConstValue {
  NoInlinable,
  Inlinable(EvaluatedInlinableValue),
}

impl ConstValue {
  pub fn as_inlinable(&self) -> Option<&EvaluatedInlinableValue> {
    match self {
      ConstValue::Inlinable(v) => Some(v),
      _ => None,
    }
  }
}

pub struct ConstValuePlugin;

#[rspack_macros::implemented_javascript_parser_hooks]
impl<'p, 'a> JavascriptParserPlugin<'p, 'a> for ConstValuePlugin {
  fn evaluate_identifier(
    &self,
    parser: &mut JavascriptParser<'p>,
    for_name: &str,
    _member_expr_info: Option<&crate::visitors::ExpressionExpressionInfo>,
    start: u32,
    end: u32,
  ) -> Option<BasicEvaluatedExpression<'p>> {
    if for_name != INLINABLE_CONST_TAG || parser.active_synthetic_ast.is_some() {
      return None;
    }
    let tag_info = parser
      .definitions_db
      .expect_get_tag_info(parser.current_tag_info?);
    let data = ConstValueData::downcast_ref(tag_info.data.as_deref()?);
    let value = data.value.as_ref()?;
    let semantic = parser.ast.semantic;
    let decl_scope = data.scope?;
    let ref_scope = parser.definitions_db.semantic_context.scope;
    let mut cur = ref_scope;
    while cur != decl_scope {
      let scope = semantic.scope(cur);
      if scope.kind == ScopeKind::With
        || (scope.kind.is_hoist_target()
          && !scope.flags.strict
          && *parser.has_sloppy_direct_eval.get_or_insert_with(|| {
            semantic.iter_references().any(|entry| {
              entry.reference.symbol.is_none()
                && parser.ast.ast.get_utf8(entry.reference.name) == "eval"
            })
          }))
      {
        return None;
      }
      cur = scope.parent?;
    }
    let binding = if parser.compiler_options.optimization.inline_exports
      && decl_scope == semantic.scope_of(parser.ast.program.node_id())?
    {
      if semantic.scope(ref_scope).hoist_target != decl_scope {
        ConstBinding::CapturedModule
      } else if start >= data.init_end {
        ConstBinding::Module
      } else {
        ConstBinding::Runtime
      }
    } else {
      ConstBinding::Runtime
    };
    parser.evaluated_const_binding = parser.evaluated_const_binding.max(binding);
    Some(match value {
      EvaluatedInlinableValue::Null => evaluate_to_null(start, end),
      EvaluatedInlinableValue::Undefined => evaluate_to_undefined(start, end),
      EvaluatedInlinableValue::Boolean(v) => evaluate_to_boolean(*v, start, end),
      EvaluatedInlinableValue::Number(v) => evaluate_to_number(*v, start, end),
      EvaluatedInlinableValue::String(v) => evaluate_to_string(v.to_string(), start, end),
    })
  }

  fn pre_declarator(
    &self,
    parser: &mut JavascriptParser<'p>,
    declarator: VariableDeclarator,
    declaration: VariableDeclaration,
  ) -> Option<bool> {
    let ast = parser.ast.ast;
    if parser.active_synthetic_ast.is_some() || declaration.kind(ast) != VariableKind::Const {
      return None;
    }
    let init = declarator.init(ast)?;
    let is_top_level = parser.is_top_level_scope();
    let pattern = declarator.id(ast);
    let Some(binding) = pattern.as_binding_identifier(ast) else {
      if is_top_level {
        tag_const_pattern(parser, pattern);
      }
      return None;
    };

    let semantic = parser.ast.semantic;
    let symbol = semantic.symbol_of(binding.node_id());
    let inline_exports = parser.compiler_options.optimization.inline_exports;
    let used_exports = parser
      .compiler_options
      .optimization
      .used_exports
      .is_enable();
    if !is_top_level {
      let symbol = symbol?;
      let uses = semantic.uses(symbol);
      if !used_exports
        || semantic.declarations(symbol).len() != 1
        || uses.is_empty()
        || uses
          .iter()
          .any(|&id| semantic.reference(id).flags.is_write())
        || !can_const_expr_evaluate(parser, init, 8)
      {
        return None;
      }
    }
    let value = if inline_exports || used_exports {
      to_evaluated_const_value(&parser.evaluate_expression(init))
    } else {
      None
    };
    if is_top_level || value.is_some() {
      tag_const_variable(
        parser,
        binding,
        ConstValueData {
          value,
          scope: symbol.map(|id| semantic.scope_of_symbol(id)),
          init_end: init.span(ast).end,
        },
      );
    }
    None
  }
}

fn can_const_expr_evaluate(parser: &JavascriptParser, expr: Expr, depth: u8) -> bool {
  if depth == 0 {
    return false;
  }
  let ast = parser.ast.ast;
  let can_evaluate = |expr| can_const_expr_evaluate(parser, expr, depth - 1);
  match ast.expr_data(expr) {
    ExprData::BooleanLiteral(_)
    | ExprData::NumericLiteral(_)
    | ExprData::BigIntLiteral(_)
    | ExprData::StringLiteral(_)
    | ExprData::NullLiteral(_)
    | ExprData::IdentifierReference(_) => true,
    ExprData::UnaryExpression(expr) => can_evaluate(expr.argument(ast)),
    ExprData::BinaryExpression(expr) => {
      can_evaluate(expr.left(ast)) && can_evaluate(expr.right(ast))
    }
    ExprData::LogicalExpression(expr) => {
      can_evaluate(expr.left(ast)) && can_evaluate(expr.right(ast))
    }
    ExprData::ConditionalExpression(expr) => {
      can_evaluate(expr.test(ast))
        && can_evaluate(expr.consequent(ast))
        && can_evaluate(expr.alternate(ast))
    }
    ExprData::TemplateLiteral(expr) => ast.nodes(expr.expressions(ast)).all(can_evaluate),
    ExprData::MemberExpression(expr) if !expr.computed(ast) && !expr.optional(ast) => {
      can_evaluate(expr.object(ast))
    }
    _ => false,
  }
}

impl JavascriptParser<'_> {
  pub(crate) fn evaluate_tree_shaking_key(&mut self, expr: Expr) -> Option<Atom> {
    if !self.compiler_options.optimization.used_exports.is_enable()
      || self.active_synthetic_ast.is_some()
      || !can_const_expr_evaluate(self, expr, 8)
    {
      return None;
    }
    tree_shaking_key(&self.evaluate_expression(expr))
  }
}

pub(crate) fn tree_shaking_key(evaluated: &BasicEvaluatedExpression) -> Option<Atom> {
  if evaluated.could_have_side_effects() || evaluated.is_primitive_type() != Some(true) {
    return None;
  }
  if let Some(bigint) = evaluated.bigint() {
    return Some(bigint.to_string().into());
  }
  evaluated
    .as_string()
    .filter(|s| s.len() <= MAX_TREE_SHAKING_CONST_STRING_LEN)
    .map(Atom::from)
}

fn tag_const_variable(
  parser: &mut JavascriptParser,
  binding: BindingIdentifier,
  data: ConstValueData,
) {
  let ast = parser.ast.ast;
  let resolution = parser.definitions_db.resolve_binding(parser.ast, binding);
  parser.tag_variable_resolved(
    Atom::from(ast.get_utf8(binding.name(ast))),
    INLINABLE_CONST_TAG,
    Some(ConstValueData::into_any(data)),
    VariableInfoFlags::NORMAL,
    resolution,
  );
}

fn tag_const_pattern(parser: &mut JavascriptParser, pattern: BindingPattern) {
  let ast = parser.ast.ast;
  match ast.binding_pattern_data(pattern) {
    BindingPatternData::BindingIdentifier(identifier) => {
      tag_const_variable(
        parser,
        identifier,
        ConstValueData {
          value: None,
          scope: None,
          init_end: 0,
        },
      );
    }
    BindingPatternData::ArrayPattern(array) => {
      for elem in ast.optional_nodes(array.elements(ast)).flatten() {
        tag_const_pattern(parser, elem);
      }
      if let Some(rest) = array.rest(ast) {
        tag_const_pattern(parser, rest.argument(ast));
      }
    }
    BindingPatternData::AssignmentPattern(assignment) => {
      tag_const_pattern(parser, assignment.left(ast));
    }
    BindingPatternData::ObjectPattern(object) => {
      for property in ast.nodes(object.properties(ast)) {
        tag_const_pattern(parser, property.value(ast));
      }
      if let Some(rest) = object.rest(ast) {
        tag_const_pattern(parser, rest.argument(ast));
      }
    }
    BindingPatternData::BindingRestElement(rest) => {
      tag_const_pattern(parser, rest.argument(ast));
    }
    BindingPatternData::SimpleAssignmentTarget(_) => {}
  }
}

pub(super) fn to_evaluated_const_value(
  evaluated: &BasicEvaluatedExpression,
) -> Option<EvaluatedInlinableValue> {
  if evaluated.could_have_side_effects() {
    None
  } else if evaluated.is_bool() {
    Some(EvaluatedInlinableValue::new_boolean(evaluated.bool()))
  } else if evaluated.is_number() {
    Some(EvaluatedInlinableValue::new_number(evaluated.number()))
  } else if evaluated.is_string() {
    Some(EvaluatedInlinableValue::new_string(
      evaluated.string().into(),
    ))
  } else if evaluated.is_null() {
    Some(EvaluatedInlinableValue::new_null())
  } else if evaluated.is_undefined() {
    Some(EvaluatedInlinableValue::new_undefined())
  } else {
    None
  }
}
