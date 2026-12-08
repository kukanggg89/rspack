use std::{
  borrow::Cow,
  fmt,
  path::{Path, PathBuf},
  sync::Arc,
};

/// A visitor that receives the typed values of structured fields.
pub trait Visit {
  fn record_str(&mut self, field: &'static str, value: &str);
  fn record_i64(&mut self, field: &'static str, value: i64);
  fn record_u64(&mut self, field: &'static str, value: u64);
  fn record_f64(&mut self, field: &'static str, value: f64);
  fn record_bool(&mut self, field: &'static str, value: bool);
  fn record_debug(&mut self, field: &'static str, value: &dyn fmt::Debug);
  fn record_display(&mut self, field: &'static str, value: fmt::Arguments<'_>);
}

/// A structured field value.
pub trait Value {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit);
}

impl<T: Value + ?Sized> Value for &T {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    (**self).record(field, visitor);
  }
}

impl Value for str {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_str(field, self);
  }
}

impl Value for String {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_str(field, self);
  }
}

impl Value for Box<str> {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_str(field, self);
  }
}

impl Value for Arc<str> {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_str(field, self);
  }
}

impl Value for Cow<'_, str> {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_str(field, self);
  }
}

impl<T: Value> Value for Option<T> {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    if let Some(value) = self {
      value.record(field, visitor);
    }
  }
}

impl Value for Path {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_debug(field, &self);
  }
}

impl Value for PathBuf {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_debug(field, self);
  }
}

macro_rules! impl_int_value {
  ($($ty:ty => $record:ident),* $(,)?) => {
    $(
      #[allow(trivial_numeric_casts)]
      impl Value for $ty {
        fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
          visitor.$record(field, *self as _);
        }
      }
    )*
  };
}

impl_int_value!(
  i8 => record_i64,
  i16 => record_i64,
  i32 => record_i64,
  i64 => record_i64,
  isize => record_i64,
  u8 => record_u64,
  u16 => record_u64,
  u32 => record_u64,
  u64 => record_u64,
  usize => record_u64,
);

impl Value for i128 {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_display(field, format_args!("{self}"));
  }
}

impl Value for u128 {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_display(field, format_args!("{self}"));
  }
}

impl Value for f32 {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_f64(field, *self as f64);
  }
}

impl Value for f64 {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_f64(field, *self);
  }
}

impl Value for bool {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_bool(field, *self);
  }
}

impl Value for char {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_display(field, format_args!("{self}"));
  }
}

/// A `Debug`-formatted field value, produced by `?value` syntax.
pub struct DebugValue<T>(T);

pub fn debug<T>(value: T) -> DebugValue<T> {
  DebugValue(value)
}

impl<T: fmt::Debug> Value for DebugValue<T> {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_debug(field, &self.0);
  }
}

/// A `Display`-formatted field value, produced by `%value` syntax.
pub struct DisplayValue<T>(T);

pub fn display<T: fmt::Display>(value: T) -> DisplayValue<T> {
  DisplayValue(value)
}

impl<T: fmt::Display> Value for DisplayValue<T> {
  fn record(&self, field: &'static str, visitor: &mut dyn Visit) {
    visitor.record_display(field, format_args!("{}", self.0));
  }
}

/// A single named field value.
pub struct Field<'a> {
  name: &'static str,
  value: &'a dyn Value,
}

impl<'a> Field<'a> {
  pub fn new(name: &'static str, value: &'a dyn Value) -> Self {
    Self { name, value }
  }

  pub const fn name(&self) -> &'static str {
    self.name
  }

  pub fn record(&self, visitor: &mut dyn Visit) {
    self.value.record(self.name, visitor);
  }
}
