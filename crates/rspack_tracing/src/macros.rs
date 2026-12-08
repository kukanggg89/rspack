//! Lightweight tracing macros that dispatch to Rspack's subscriber interface.

#[macro_export]
macro_rules! trace {
  (target: $target:expr, $($rest:tt)*) => {
    $crate::__rspack_tracing_event!($crate::Level::TRACE, $target, $($rest)*)
  };
  ($($rest:tt)*) => {
    $crate::__rspack_tracing_event!($crate::Level::TRACE, module_path!(), $($rest)*)
  };
}

#[macro_export]
macro_rules! debug {
  (target: $target:expr, $($rest:tt)*) => {
    $crate::__rspack_tracing_event!($crate::Level::DEBUG, $target, $($rest)*)
  };
  ($($rest:tt)*) => {
    $crate::__rspack_tracing_event!($crate::Level::DEBUG, module_path!(), $($rest)*)
  };
}

#[macro_export]
macro_rules! info {
  (target: $target:expr, $($rest:tt)*) => {
    $crate::__rspack_tracing_event!($crate::Level::INFO, $target, $($rest)*)
  };
  ($($rest:tt)*) => {
    $crate::__rspack_tracing_event!($crate::Level::INFO, module_path!(), $($rest)*)
  };
}

#[macro_export]
macro_rules! warn {
  (target: $target:expr, $($rest:tt)*) => {
    $crate::__rspack_tracing_event!($crate::Level::WARN, $target, $($rest)*)
  };
  ($($rest:tt)*) => {
    $crate::__rspack_tracing_event!($crate::Level::WARN, module_path!(), $($rest)*)
  };
}

#[macro_export]
macro_rules! error {
  (target: $target:expr, $($rest:tt)*) => {
    $crate::__rspack_tracing_event!($crate::Level::ERROR, $target, $($rest)*)
  };
  ($($rest:tt)*) => {
    $crate::__rspack_tracing_event!($crate::Level::ERROR, module_path!(), $($rest)*)
  };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __rspack_tracing_event {
  ($lvl:expr, $target:expr, name: $name:expr, $($rest:tt)*) => {{
    if $crate::__private::active($lvl) {
      let __rspack_tracing_name: &'static str = $name;
      let __rspack_tracing_target: &'static str = $target;
      let __rspack_tracing_file = file!();
      let __rspack_tracing_fields_len = $crate::__rspack_tracing_field_count!($($rest)*);
      if __rspack_tracing_name.len() <= 0xff
        && __rspack_tracing_target.len() <= 0xfff
        && __rspack_tracing_file.len() <= 0xfff
        && __rspack_tracing_fields_len <= 0xff
        && line!() <= 0xffff
      {
        // SAFETY: the pointers come from `&str` values and the field array
        // that live for the duration of this call; the lengths are checked
        // above and encoded in the packed word.
        unsafe {
          $crate::__private::dispatch_event_packed(
            __rspack_tracing_name.as_ptr(),
          __rspack_tracing_target.as_ptr(),
          __rspack_tracing_file.as_ptr(),
          $crate::__rspack_tracing_fields!($($rest)*).as_ptr(),
          ($crate::__private::level_to_u8($lvl) as u64)
            | (__rspack_tracing_name.len() as u64) << 8
            | (__rspack_tracing_target.len() as u64) << 16
            | (__rspack_tracing_file.len() as u64) << 28
            | (__rspack_tracing_fields_len as u64) << 40
            | (line!() as u64) << 48,
            ::core::option::Option::None,
          );
        }
      } else {
        $crate::__private::dispatch_event(
          __rspack_tracing_name,
          __rspack_tracing_target,
          $lvl,
          __rspack_tracing_file,
          line!(),
          $crate::__rspack_tracing_fields!($($rest)*),
          ::core::option::Option::None,
        );
      }
    }
  }};
  ($lvl:expr, $target:expr, name: $name:expr) => {
    $crate::__rspack_tracing_event!($lvl, $target, name: $name,)
  };
  ($lvl:expr, $target:expr, $($rest:tt)*) => {
    $crate::__rspack_tracing_event!($lvl, $target, name: "", $($rest)*)
  };
}

#[macro_export]
macro_rules! trace_span {
  (target: $target:expr, $name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($crate::Level::TRACE, $target, $name, $($fields)*)
  };
  (target: $target:expr, $name:expr) => {
    $crate::__rspack_tracing_span!($crate::Level::TRACE, $target, $name,)
  };
  ($name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($crate::Level::TRACE, module_path!(), $name, $($fields)*)
  };
  ($name:expr) => {
    $crate::__rspack_tracing_span!($crate::Level::TRACE, module_path!(), $name,)
  };
}

#[macro_export]
macro_rules! debug_span {
  (target: $target:expr, $name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($crate::Level::DEBUG, $target, $name, $($fields)*)
  };
  (target: $target:expr, $name:expr) => {
    $crate::__rspack_tracing_span!($crate::Level::DEBUG, $target, $name,)
  };
  ($name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($crate::Level::DEBUG, module_path!(), $name, $($fields)*)
  };
  ($name:expr) => {
    $crate::__rspack_tracing_span!($crate::Level::DEBUG, module_path!(), $name,)
  };
}

#[macro_export]
macro_rules! info_span {
  (target: $target:expr, $name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($crate::Level::INFO, $target, $name, $($fields)*)
  };
  (target: $target:expr, $name:expr) => {
    $crate::__rspack_tracing_span!($crate::Level::INFO, $target, $name,)
  };
  ($name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($crate::Level::INFO, module_path!(), $name, $($fields)*)
  };
  ($name:expr) => {
    $crate::__rspack_tracing_span!($crate::Level::INFO, module_path!(), $name,)
  };
}

#[macro_export]
macro_rules! warn_span {
  (target: $target:expr, $name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($crate::Level::WARN, $target, $name, $($fields)*)
  };
  (target: $target:expr, $name:expr) => {
    $crate::__rspack_tracing_span!($crate::Level::WARN, $target, $name,)
  };
  ($name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($crate::Level::WARN, module_path!(), $name, $($fields)*)
  };
  ($name:expr) => {
    $crate::__rspack_tracing_span!($crate::Level::WARN, module_path!(), $name,)
  };
}

#[macro_export]
macro_rules! error_span {
  (target: $target:expr, $name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($crate::Level::ERROR, $target, $name, $($fields)*)
  };
  (target: $target:expr, $name:expr) => {
    $crate::__rspack_tracing_span!($crate::Level::ERROR, $target, $name,)
  };
  ($name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($crate::Level::ERROR, module_path!(), $name, $($fields)*)
  };
  ($name:expr) => {
    $crate::__rspack_tracing_span!($crate::Level::ERROR, module_path!(), $name,)
  };
}

#[macro_export]
macro_rules! span {
  (target: $target:expr, $lvl:expr, $name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($lvl, $target, $name, $($fields)*)
  };
  (target: $target:expr, $lvl:expr, $name:expr) => {
    $crate::__rspack_tracing_span!($lvl, $target, $name,)
  };
  ($lvl:expr, $name:expr, $($fields:tt)*) => {
    $crate::__rspack_tracing_span!($lvl, module_path!(), $name, $($fields)*)
  };
  ($lvl:expr, $name:expr) => {
    $crate::__rspack_tracing_span!($lvl, module_path!(), $name,)
  };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __rspack_tracing_span {
  ($lvl:expr, $target:expr, $name:expr, $($fields:tt)*) => {{
    if $crate::__private::active($lvl) {
      let __rspack_tracing_name: &'static str = $name;
      let __rspack_tracing_target: &'static str = $target;
      let __rspack_tracing_file = file!();
      let __rspack_tracing_fields_len = $crate::__rspack_tracing_field_count!($($fields)*);
      if __rspack_tracing_name.len() <= 0xff
        && __rspack_tracing_target.len() <= 0xfff
        && __rspack_tracing_file.len() <= 0xfff
        && __rspack_tracing_fields_len <= 0xff
        && line!() <= 0xffff
      {
        // SAFETY: the pointers come from `&str` values and the field array
        // that live for the duration of this call; the lengths are checked
        // above and encoded in the packed word.
        unsafe {
          $crate::__private::new_span_packed(
            __rspack_tracing_name.as_ptr(),
            __rspack_tracing_target.as_ptr(),
            __rspack_tracing_file.as_ptr(),
            $crate::__rspack_tracing_fields!($($fields)*).as_ptr(),
            ($crate::__private::level_to_u8($lvl) as u64)
              | (__rspack_tracing_name.len() as u64) << 8
              | (__rspack_tracing_target.len() as u64) << 16
              | (__rspack_tracing_file.len() as u64) << 28
              | (__rspack_tracing_fields_len as u64) << 40
              | (line!() as u64) << 48,
            ::core::option::Option::None,
          )
        }
      } else {
        $crate::__private::new_span(
          __rspack_tracing_name,
          __rspack_tracing_target,
          $lvl,
          __rspack_tracing_file,
          line!(),
          $crate::__rspack_tracing_fields!($($fields)*),
          ::core::option::Option::None,
        )
      }
    } else {
      $crate::Span::none()
    }
  }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __rspack_tracing_field_count {
  () => { 0u64 };
  ($($k:ident).+ = ?$val:expr, $($rest:tt)*) => {
    1u64 + $crate::__rspack_tracing_field_count!($($rest)*)
  };
  ($($k:ident).+ = ?$val:expr) => { 1u64 };
  ($($k:ident).+ = %$val:expr, $($rest:tt)*) => {
    1u64 + $crate::__rspack_tracing_field_count!($($rest)*)
  };
  ($($k:ident).+ = %$val:expr) => { 1u64 };
  ($($k:ident).+ = $val:expr, $($rest:tt)*) => {
    1u64 + $crate::__rspack_tracing_field_count!($($rest)*)
  };
  ($($k:ident).+ = $val:expr) => { 1u64 };
  (?$k:ident, $($rest:tt)*) => { 1u64 + $crate::__rspack_tracing_field_count!($($rest)*) };
  (?$k:ident) => { 1u64 };
  (%$k:ident, $($rest:tt)*) => { 1u64 + $crate::__rspack_tracing_field_count!($($rest)*) };
  (%$k:ident) => { 1u64 };
  ($k:ident, $($rest:tt)*) => { 1u64 + $crate::__rspack_tracing_field_count!($($rest)*) };
  ($k:ident) => { 1u64 };
  ($($msg:tt)+) => { 1u64 };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __rspack_tracing_fields {
  () => {
    &[]
  };
  (@ [ $($out:expr),* $(,)? ]) => {
    &[ $($out),* ]
  };
  (@ [ $($out:expr),* $(,)? ] $($k:ident).+ = ?$val:expr, $($rest:tt)*) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($($k).+), &$crate::debug(&$val)) ] $($rest)*)
  };
  (@ [ $($out:expr),* $(,)? ] $($k:ident).+ = ?$val:expr) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($($k).+), &$crate::debug(&$val)) ])
  };
  (@ [ $($out:expr),* $(,)? ] $($k:ident).+ = %$val:expr, $($rest:tt)*) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($($k).+), &$crate::display(&$val)) ] $($rest)*)
  };
  (@ [ $($out:expr),* $(,)? ] $($k:ident).+ = %$val:expr) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($($k).+), &$crate::display(&$val)) ])
  };
  (@ [ $($out:expr),* $(,)? ] $($k:ident).+ = $val:expr, $($rest:tt)*) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($($k).+), &$val) ] $($rest)*)
  };
  (@ [ $($out:expr),* $(,)? ] $($k:ident).+ = $val:expr) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($($k).+), &$val) ])
  };
  (@ [ $($out:expr),* $(,)? ] ?$k:ident, $($rest:tt)*) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($k), &$crate::debug(&$k)) ] $($rest)*)
  };
  (@ [ $($out:expr),* $(,)? ] ?$k:ident) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($k), &$crate::debug(&$k)) ])
  };
  (@ [ $($out:expr),* $(,)? ] %$k:ident, $($rest:tt)*) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($k), &$crate::display(&$k)) ] $($rest)*)
  };
  (@ [ $($out:expr),* $(,)? ] %$k:ident) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($k), &$crate::display(&$k)) ])
  };
  (@ [ $($out:expr),* $(,)? ] $k:ident, $($rest:tt)*) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($k), &$k) ] $($rest)*)
  };
  (@ [ $($out:expr),* $(,)? ] $k:ident) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new(stringify!($k), &$k) ])
  };
  (@ [ $($out:expr),* $(,)? ] $($msg:tt)+) => {
    $crate::__rspack_tracing_fields!(@ [ $($out,)* $crate::Field::new("message", &$crate::display(format_args!($($msg)+))) ])
  };
  ($($fields:tt)+) => {
    $crate::__rspack_tracing_fields!(@ [] $($fields)+)
  };
}
