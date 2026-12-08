use std::{
  cell::RefCell,
  fmt,
  future::Future,
  pin::Pin,
  sync::atomic::{AtomicU64, Ordering},
  task::{Context, Poll},
};

pub use tracing::span::Id as SpanId;

use crate::{Fields, Metadata, subscriber};

#[derive(Clone)]
struct SpanInner {
  id: SpanId,
  metadata: Metadata<'static>,
}

thread_local! {
  static CURRENT: RefCell<Vec<SpanInner>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn current_span_id() -> Option<SpanId> {
  CURRENT.with(|stack| stack.borrow().last().map(|inner| inner.id.clone()))
}

/// A handle to a span.
///
/// The handle returned by the span macros owns the span and closes it when
/// dropped. Handles obtained from [`Span::current`] or by cloning are
/// non-owning and do not extend the span's lifetime.
pub struct Span {
  inner: Option<SpanInner>,
  owns: bool,
}

impl Clone for Span {
  fn clone(&self) -> Self {
    Self {
      inner: self.inner.clone(),
      owns: false,
    }
  }
}

impl Drop for Span {
  #[inline(never)]
  fn drop(&mut self) {
    if self.owns
      && let Some(inner) = self.inner.take()
    {
      subscriber::close(inner.id);
    }
  }
}

impl Span {
  /// Creates a disabled span.
  pub const fn none() -> Self {
    Self {
      inner: None,
      owns: false,
    }
  }

  /// Creates a span if the callsite is enabled.
  pub fn new(metadata: &Metadata<'static>, fields: &mut Fields<'_>) -> Self {
    subscriber::new_span_from_metadata(metadata, fields, None)
  }

  /// Returns the span that is currently entered on this thread, if any.
  pub fn current() -> Self {
    CURRENT.with(|stack| {
      stack.borrow().last().map_or_else(Self::none, |inner| Self {
        inner: Some(inner.clone()),
        owns: false,
      })
    })
  }

  pub(crate) fn from_parts(id: SpanId, metadata: Metadata<'static>) -> Self {
    Self {
      inner: Some(SpanInner { id, metadata }),
      owns: true,
    }
  }

  pub fn is_disabled(&self) -> bool {
    self.inner.is_none()
  }

  pub fn id(&self) -> Option<SpanId> {
    self.inner.as_ref().map(|inner| inner.id.clone())
  }

  pub fn metadata(&self) -> Option<Metadata<'static>> {
    self.inner.as_ref().map(|inner| inner.metadata)
  }

  /// Enters this span for the duration of the returned guard.
  #[inline(never)]
  pub fn enter(&self) -> Entered<'_> {
    if let Some(inner) = &self.inner {
      CURRENT.with(|stack| stack.borrow_mut().push(inner.clone()));
      subscriber::enter(inner.id.clone());
    }
    Entered { span: self }
  }

  /// Runs `f` inside this span.
  pub fn in_scope<T>(&self, f: impl FnOnce() -> T) -> T {
    let _guard = self.enter();
    f()
  }
}

impl fmt::Debug for Span {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match &self.inner {
      Some(inner) => f
        .debug_struct("Span")
        .field("name", &inner.metadata.name())
        .field("id", &inner.id)
        .finish(),
      None => f.write_str("Span(disabled)"),
    }
  }
}

/// Guard returned by [`Span::enter`].
pub struct Entered<'a> {
  span: &'a Span,
}

impl Drop for Entered<'_> {
  #[inline(never)]
  fn drop(&mut self) {
    if let Some(inner) = &self.span.inner {
      CURRENT.with(|stack| {
        let mut stack = stack.borrow_mut();
        if let Some(top) = stack.pop() {
          debug_assert_eq!(top.id, inner.id, "span guards dropped out of order");
        }
      });
      subscriber::exit(inner.id.clone());
    }
  }
}

pin_project_lite::pin_project! {
  /// A future that enters a span every time it is polled.
  pub struct Instrumented<T> {
    #[pin]
    inner: T,
    span: Span,
  }
}

impl<T: Future> Future for Instrumented<T> {
  type Output = T::Output;

  fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
    let this = self.project();
    if this.span.is_disabled() {
      return this.inner.poll(cx);
    }
    let _guard = this.span.enter();
    this.inner.poll(cx)
  }
}

pin_project_lite::pin_project! {
  /// A future whose span is created on the first poll, while the inner future
  /// is constructed eagerly.
  pub struct LazySpan<F, SF> {
    factory: Option<SF>,
    span: Span,
    #[pin]
    inner: F,
  }
}

/// Creates a future whose span is built on the first poll.
///
/// The span factory must not borrow values captured by `inner`.
pub fn lazy_span<F, SF>(inner: F, factory: SF) -> LazySpan<F, SF>
where
  F: Future,
  SF: FnOnce() -> Span,
{
  LazySpan {
    factory: Some(factory),
    span: Span::none(),
    inner,
  }
}

impl<F, SF> Future for LazySpan<F, SF>
where
  F: Future,
  SF: FnOnce() -> Span,
{
  type Output = F::Output;

  fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
    let this = self.project();
    if let Some(factory) = this.factory.take() {
      *this.span = factory();
    }
    let span = &mut *this.span;
    if span.is_disabled() {
      return this.inner.poll(cx);
    }
    let _guard = span.enter();
    this.inner.poll(cx)
  }
}

/// Attaches a span to a future.
pub trait Instrument: Sized {
  fn instrument(self, span: Span) -> Instrumented<Self> {
    Instrumented { inner: self, span }
  }

  fn in_current_span(self) -> Instrumented<Self> {
    self.instrument(Span::current())
  }
}

impl<T> Instrument for T {}

static NEXT_SPAN_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn enter_external(id: SpanId, metadata: Metadata<'static>) {
  CURRENT.with(|stack| {
    stack.borrow_mut().push(SpanInner {
      id: id.clone(),
      metadata,
    })
  });
  subscriber::enter(id);
}

pub(crate) fn exit_external(id: SpanId) {
  CURRENT.with(|stack| {
    let mut stack = stack.borrow_mut();
    if let Some(top) = stack.pop() {
      debug_assert_eq!(top.id, id, "span guards dropped out of order");
    }
  });
  subscriber::exit(id);
}

pub(crate) fn next_span_id() -> SpanId {
  SpanId::from_u64(NEXT_SPAN_ID.fetch_add(1, Ordering::Relaxed))
}
