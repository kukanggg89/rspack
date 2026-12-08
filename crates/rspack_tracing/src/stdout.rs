use std::{
  collections::HashMap,
  sync::{Arc, Mutex},
  time::{Duration, Instant},
};

use crate::{
  Event, Field, Level, Metadata, SpanId, Subscriber, TraceEvent, Tracer,
  json::{
    begin_field, push_bool_field, push_f64_field, push_i64_field, push_str_field, push_u64_field,
  },
  time,
  tracer::SharedWriter,
};

/// Writes JSON Lines logs.
#[derive(Default)]
pub struct StdoutTracer {
  begin_ts: u64,
  writer: Option<SharedWriter>,
}

impl Tracer for StdoutTracer {
  fn setup(&mut self, output: &str) -> Option<Box<dyn Subscriber>> {
    self.begin_ts = time::now_micros();

    let writer: SharedWriter = match output {
      "stdout" => Arc::new(Mutex::new(std::io::stdout())),
      "stderr" => Arc::new(Mutex::new(std::io::stderr())),
      path => {
        let file = std::fs::File::create(path)
          .unwrap_or_else(|e| panic!("Failed to create trace file: {path} due to {e}"));
        Arc::new(Mutex::new(file))
      }
    };

    self.writer = Some(Arc::clone(&writer));
    Some(Box::new(StdoutSubscriber {
      writer,
      spans: Mutex::new(HashMap::new()),
    }))
  }

  fn sync_trace(&mut self, events: Vec<TraceEvent>) {
    let Some(writer) = &self.writer else {
      return;
    };

    let mut pending: HashMap<u32, TraceEvent> = HashMap::new();
    for event in events {
      match event.ph.as_str() {
        "b" => {
          pending.insert(event.uuid, event);
        }
        "e" => {
          let Some(begin) = pending.remove(&event.uuid) else {
            continue;
          };
          let duration_ns = event.ts.saturating_sub(begin.ts);

          let mut out = String::with_capacity(256);
          out.push('{');
          let mut first = true;
          push_str_field(
            &mut out,
            &mut first,
            "timestamp",
            &time::format_timestamp_micros(self.begin_ts + begin.ts / 1_000),
          );
          push_str_field(&mut out, &mut first, "level", "DEBUG");
          begin_field(&mut out, &mut first, "fields");
          out.push('{');
          let mut first_field = true;
          push_str_field(&mut out, &mut first_field, "message", "close");
          push_str_field(
            &mut out,
            &mut first_field,
            "time.busy",
            &format!("{:.2}ms", duration_ns as f64 / 1_000_000.0),
          );
          if let Some(args) = begin.args {
            for (key, value) in args {
              push_str_field(&mut out, &mut first_field, &key, &value);
            }
          }
          out.push('}');
          push_str_field(&mut out, &mut first, "target", "javascript");
          if let Some(track_name) = begin.track_name {
            begin_field(&mut out, &mut first, "span");
            out.push('{');
            let mut first_span = true;
            push_str_field(&mut out, &mut first_span, "name", &track_name);
            out.push('}');
          }
          out.push('}');

          let mut writer = writer.lock().expect("Failed to lock writer");
          let _ = writeln!(writer, "{out}");
        }
        _ => {}
      }
    }

    let _ = writer.lock().expect("Failed to lock writer").flush();
  }

  fn teardown(&mut self) {
    if let Some(writer) = &self.writer {
      let _ = writer.lock().expect("Failed to lock writer").flush();
    }
  }
}

struct StdoutSubscriber {
  writer: SharedWriter,
  spans: Mutex<HashMap<SpanId, SpanState>>,
}

struct SpanState {
  name: &'static str,
  target: &'static str,
  level: Level,
  fields: Vec<(&'static str, StoredValue)>,
  parent: Option<SpanId>,
  busy_ns: u64,
  idle_ns: u64,
  last: Instant,
  entered: bool,
}

#[derive(Clone, Debug)]
enum StoredValue {
  Str(String),
  I64(i64),
  U64(u64),
  F64(f64),
  Bool(bool),
}

#[derive(Default)]
struct FieldsVisitor(Vec<(&'static str, StoredValue)>);

impl crate::Visit for FieldsVisitor {
  fn record_str(&mut self, field: &'static str, value: &str) {
    self.0.push((field, StoredValue::Str(value.to_owned())));
  }

  fn record_i64(&mut self, field: &'static str, value: i64) {
    self.0.push((field, StoredValue::I64(value)));
  }

  fn record_u64(&mut self, field: &'static str, value: u64) {
    self.0.push((field, StoredValue::U64(value)));
  }

  fn record_f64(&mut self, field: &'static str, value: f64) {
    self.0.push((field, StoredValue::F64(value)));
  }

  fn record_bool(&mut self, field: &'static str, value: bool) {
    self.0.push((field, StoredValue::Bool(value)));
  }

  fn record_debug(&mut self, field: &'static str, value: &dyn std::fmt::Debug) {
    self.0.push((field, StoredValue::Str(format!("{value:?}"))));
  }

  fn record_display(&mut self, field: &'static str, value: std::fmt::Arguments<'_>) {
    self.0.push((field, StoredValue::Str(value.to_string())));
  }
}

struct JsonFields<'a> {
  out: &'a mut String,
  first: &'a mut bool,
}

impl crate::Visit for JsonFields<'_> {
  fn record_str(&mut self, field: &'static str, value: &str) {
    push_str_field(self.out, self.first, field, value);
  }

  fn record_i64(&mut self, field: &'static str, value: i64) {
    push_i64_field(self.out, self.first, field, value);
  }

  fn record_u64(&mut self, field: &'static str, value: u64) {
    push_u64_field(self.out, self.first, field, value);
  }

  fn record_f64(&mut self, field: &'static str, value: f64) {
    push_f64_field(self.out, self.first, field, value);
  }

  fn record_bool(&mut self, field: &'static str, value: bool) {
    push_bool_field(self.out, self.first, field, value);
  }

  fn record_debug(&mut self, field: &'static str, value: &dyn std::fmt::Debug) {
    push_str_field(self.out, self.first, field, &format!("{value:?}"));
  }

  fn record_display(&mut self, field: &'static str, value: std::fmt::Arguments<'_>) {
    push_str_field(self.out, self.first, field, &value.to_string());
  }
}

impl Subscriber for StdoutSubscriber {
  fn event(&self, event: &Event<'_>, parent: Option<SpanId>) {
    let metadata = event.metadata();

    let mut out = String::with_capacity(256);
    out.push('{');
    let mut first = true;
    push_str_field(
      &mut out,
      &mut first,
      "timestamp",
      &time::format_timestamp_micros(time::now_micros()),
    );
    push_str_field(&mut out, &mut first, "level", metadata.level().as_str());
    begin_field(&mut out, &mut first, "fields");
    out.push('{');
    {
      let mut first_field = true;
      let mut visitor = JsonFields {
        out: &mut out,
        first: &mut first_field,
      };
      event.record(&mut visitor);
    }
    out.push('}');
    push_str_field(&mut out, &mut first, "target", metadata.target());

    {
      let spans = self.spans.lock().expect("Failed to lock spans");
      if let Some(parent) = parent
        && let Some(state) = spans.get(&parent)
      {
        begin_field(&mut out, &mut first, "span");
        push_span_object(&mut out, state);

        begin_field(&mut out, &mut first, "spans");
        out.push('[');
        let mut first_span = true;
        for state in ancestor_chain(&spans, Some(parent)) {
          if !first_span {
            out.push(',');
          }
          first_span = false;
          push_span_object(&mut out, state);
        }
        out.push(']');
      }
    }

    out.push('}');
    write_line(&self.writer, &out);
  }

  fn new_span(
    &self,
    id: SpanId,
    metadata: &Metadata<'static>,
    fields: &[Field<'_>],
    parent: Option<SpanId>,
  ) {
    let mut visitor = FieldsVisitor::default();
    for field in fields {
      field.record(&mut visitor);
    }
    let state = SpanState {
      name: metadata.name(),
      target: metadata.target(),
      level: metadata.level(),
      fields: visitor.0,
      parent,
      busy_ns: 0,
      idle_ns: 0,
      last: Instant::now(),
      entered: false,
    };
    self
      .spans
      .lock()
      .expect("Failed to lock spans")
      .insert(id, state);
  }

  fn enter(&self, id: SpanId) {
    let mut spans = self.spans.lock().expect("Failed to lock spans");
    if let Some(state) = spans.get_mut(&id)
      && !state.entered
    {
      let now = Instant::now();
      state.idle_ns += now.duration_since(state.last).as_nanos() as u64;
      state.last = now;
      state.entered = true;
    }
  }

  fn exit(&self, id: SpanId) {
    let mut spans = self.spans.lock().expect("Failed to lock spans");
    if let Some(state) = spans.get_mut(&id)
      && state.entered
    {
      let now = Instant::now();
      state.busy_ns += now.duration_since(state.last).as_nanos() as u64;
      state.last = now;
      state.entered = false;
    }
  }

  fn close(&self, id: SpanId) {
    let Some(mut state) = self.spans.lock().expect("Failed to lock spans").remove(&id) else {
      return;
    };

    let now = Instant::now();
    if state.entered {
      state.busy_ns += now.duration_since(state.last).as_nanos() as u64;
    } else {
      state.idle_ns += now.duration_since(state.last).as_nanos() as u64;
    }

    let mut out = String::with_capacity(256);
    out.push('{');
    let mut first = true;
    push_str_field(
      &mut out,
      &mut first,
      "timestamp",
      &time::format_timestamp_micros(time::now_micros()),
    );
    push_str_field(&mut out, &mut first, "level", state.level.as_str());
    begin_field(&mut out, &mut first, "fields");
    out.push('{');
    let mut first_field = true;
    push_str_field(&mut out, &mut first_field, "message", "close");
    push_str_field(
      &mut out,
      &mut first_field,
      "time.busy",
      &format!("{:?}", Duration::from_nanos(state.busy_ns)),
    );
    push_str_field(
      &mut out,
      &mut first_field,
      "time.idle",
      &format!("{:?}", Duration::from_nanos(state.idle_ns)),
    );
    for (key, value) in &state.fields {
      push_stored_value(&mut out, &mut first_field, key, value);
    }
    out.push('}');
    push_str_field(&mut out, &mut first, "target", state.target);
    begin_field(&mut out, &mut first, "span");
    push_span_object(&mut out, &state);

    {
      let spans = self.spans.lock().expect("Failed to lock spans");
      begin_field(&mut out, &mut first, "spans");
      out.push('[');
      let mut first_span = true;
      for ancestor in ancestor_chain(&spans, state.parent) {
        if !first_span {
          out.push(',');
        }
        first_span = false;
        push_span_object(&mut out, ancestor);
      }
      out.push(']');
    }

    out.push('}');
    write_line(&self.writer, &out);
  }
}

fn write_line(writer: &SharedWriter, line: &str) {
  let mut writer = writer.lock().expect("Failed to lock writer");
  let _ = writeln!(writer, "{line}");
}

fn push_span_object(out: &mut String, state: &SpanState) {
  out.push('{');
  let mut first = true;
  push_str_field(out, &mut first, "name", state.name);
  for (key, value) in &state.fields {
    push_stored_value(out, &mut first, key, value);
  }
  out.push('}');
}

fn push_stored_value(out: &mut String, first: &mut bool, key: &str, value: &StoredValue) {
  match value {
    StoredValue::Str(value) => push_str_field(out, first, key, value),
    StoredValue::I64(value) => push_i64_field(out, first, key, *value),
    StoredValue::U64(value) => push_u64_field(out, first, key, *value),
    StoredValue::F64(value) => push_f64_field(out, first, key, *value),
    StoredValue::Bool(value) => push_bool_field(out, first, key, *value),
  }
}

fn ancestor_chain(spans: &HashMap<SpanId, SpanState>, parent: Option<SpanId>) -> Vec<&SpanState> {
  let mut chain = Vec::new();
  let mut current = parent;
  while let Some(id) = current {
    let Some(state) = spans.get(&id) else {
      break;
    };
    chain.push(state);
    current = state.parent.clone();
  }
  chain.reverse();
  chain
}
