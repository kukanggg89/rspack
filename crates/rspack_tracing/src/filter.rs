use std::fmt;

use crate::{Level, LevelFilter, level::level_to_u8};

/// Numeric value above every [`Level`], used for "disabled" directives.
const OFF_LEVEL: u8 = 6;

/// Error returned when a filter directive cannot be parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError;

impl fmt::Display for ParseError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("invalid tracing filter directive")
  }
}

impl std::error::Error for ParseError {}

#[derive(Clone, Debug)]
struct Directive {
  target: Option<String>,
  level: LevelFilter,
}

/// A lightweight replacement for `tracing_subscriber::EnvFilter`.
///
/// Supported directives are the subset documented for `RSPACK_PROFILE`:
/// `level`, `target`, `target=level`, and comma-separated combinations such as
/// `off,rspack_compilation_main=info` or `info,rspack_core=off`. Targets are
/// matched by prefix, and more specific (longer) targets take precedence.
#[derive(Clone, Debug)]
pub struct Filter {
  directives: Vec<Directive>,
  /// The most verbose level any directive can enable.
  min_max: u8,
}

impl Filter {
  /// Parses a comma-separated filter string. An empty string defaults to
  /// `INFO`, matching the previous `EnvFilter` configuration.
  pub fn parse(filter: &str) -> Result<Self, ParseError> {
    let mut directives = Vec::new();
    for part in filter.split(',') {
      let part = part.trim();
      if part.is_empty() {
        continue;
      }
      let directive = if let Some((target, level)) = part.split_once('=') {
        let target = target.trim();
        let level = if level.trim().is_empty() {
          LevelFilter::TRACE
        } else {
          level.trim().parse().map_err(|_| ParseError)?
        };
        Directive {
          target: (!target.is_empty()).then(|| target.to_owned()),
          level,
        }
      } else if let Ok(level) = part.parse::<LevelFilter>() {
        Directive {
          target: None,
          level,
        }
      } else {
        // A bare target enables every level for that target.
        Directive {
          target: Some(part.to_owned()),
          level: LevelFilter::TRACE,
        }
      };
      directives.push(directive);
    }

    if directives.is_empty() {
      directives.push(Directive {
        target: None,
        level: LevelFilter::INFO,
      });
    }

    // Most specific target first; the global directive (if any) sorts last.
    directives.sort_by(|a, b| {
      b.target
        .as_ref()
        .map_or(0, String::len)
        .cmp(&a.target.as_ref().map_or(0, String::len))
    });

    let min_max = directives
      .iter()
      .map(|directive| directive.level.into_level().map_or(OFF_LEVEL, level_to_u8))
      .min()
      .unwrap_or(OFF_LEVEL);

    Ok(Self {
      directives,
      min_max,
    })
  }

  /// The most verbose level any directive can enable, as a [`LevelFilter`].
  pub(crate) fn max_level_filter(&self) -> LevelFilter {
    if self.min_max >= OFF_LEVEL {
      LevelFilter::OFF
    } else {
      LevelFilter::from_level(crate::level::level_from_u8(self.min_max))
    }
  }

  pub fn enabled(&self, level: Level, target: &str) -> bool {
    for directive in &self.directives {
      let matches = directive
        .target
        .as_ref()
        .is_none_or(|filter_target| target.starts_with(filter_target));
      if matches {
        return level <= directive.level;
      }
    }
    false
  }
}
