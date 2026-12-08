use crate::{Field, Metadata, Visit};

/// An event dispatched to the active [`Subscriber`](crate::Subscriber).
pub struct Event<'a> {
  metadata: &'a Metadata<'static>,
  fields: &'a [Field<'a>],
}

impl<'a> Event<'a> {
  pub(crate) fn new(metadata: &'a Metadata<'static>, fields: &'a [Field<'a>]) -> Self {
    Self { metadata, fields }
  }

  pub fn metadata(&self) -> &'a Metadata<'static> {
    self.metadata
  }

  pub fn fields(&self) -> &'a [Field<'a>] {
    self.fields
  }

  pub fn record(&self, visitor: &mut dyn Visit) {
    for field in self.fields {
      field.record(visitor);
    }
  }
}
