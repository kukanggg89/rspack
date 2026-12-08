use std::fmt::Write;

pub(crate) fn push_json_string(out: &mut String, value: &str) {
  out.push('"');
  for ch in value.chars() {
    match ch {
      '"' => out.push_str("\\\""),
      '\\' => out.push_str("\\\\"),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      '\u{08}' => out.push_str("\\b"),
      '\u{0c}' => out.push_str("\\f"),
      ch if ch < '\u{20}' => {
        let _ = write!(out, "\\u{:04x}", ch as u32);
      }
      ch => out.push(ch),
    }
  }
  out.push('"');
}

pub(crate) fn begin_field(out: &mut String, first: &mut bool, key: &str) {
  if !*first {
    out.push(',');
  }
  *first = false;
  push_json_string(out, key);
  out.push(':');
}

pub(crate) fn push_str_field(out: &mut String, first: &mut bool, key: &str, value: &str) {
  begin_field(out, first, key);
  push_json_string(out, value);
}

pub(crate) fn push_i64_field(out: &mut String, first: &mut bool, key: &str, value: i64) {
  begin_field(out, first, key);
  let _ = write!(out, "{value}");
}

pub(crate) fn push_u64_field(out: &mut String, first: &mut bool, key: &str, value: u64) {
  begin_field(out, first, key);
  let _ = write!(out, "{value}");
}

pub(crate) fn push_f64_field(out: &mut String, first: &mut bool, key: &str, value: f64) {
  begin_field(out, first, key);
  if value.is_finite() {
    let _ = write!(out, "{value}");
  } else {
    push_json_string(out, &value.to_string());
  }
}

pub(crate) fn push_bool_field(out: &mut String, first: &mut bool, key: &str, value: bool) {
  begin_field(out, first, key);
  out.push_str(if value { "true" } else { "false" });
}
