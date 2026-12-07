use std::sync::Arc;

use napi::{JsValue, bindgen_prelude::*};
use napi_derive::napi;
use rspack_collections::Identifiable;
use rspack_core::{
  CodeFilter, Content, HashDigest, HashFunction, HashSalt, LoaderContext, LoaderDependencies,
  LoaderMetadata, LoaderParallelOptions, Mode, Module as _, RunnerContext,
  rspack_sources::BoxSource,
};
use rspack_error::{ToStringResultToRspackResultExt, error};
use rspack_loader_runner::State as LoaderState;
use rspack_napi::ThreadsafeOneShotRef;
use rspack_util::source_map::ModuleSourceMapConfig;
use rustc_hash::FxHashMap as HashMap;

use crate::{
  asset::AssetInfo,
  build_info::extract_extras_from_jsobject,
  error::{JsRspackDiagnostic, RspackError},
  module::ModuleObject,
  raw_options::{RawEnvironment, RawLoaderParallelOptions},
  source::JsSourceFromJs,
};

fn bytes_to_napi_buffer(env: sys::napi_env, bytes: &[u8]) -> Result<sys::napi_value> {
  let env_wrapper = unsafe { Env::from_raw(env) };
  let slice = BufferSlice::copy_from(&env_wrapper, bytes)?;
  unsafe { BufferSlice::to_napi_value(env, slice) }
}

/// Serialized rule options held on the existing `Arc<LoaderMetadata>` so
/// building a worker task needs only an `Arc` clone until N-API conversion.
pub struct JsSerializedLoaderOptions(Arc<LoaderMetadata>);

impl TypeName for JsSerializedLoaderOptions {
  fn type_name() -> &'static str {
    "Buffer"
  }

  fn value_type() -> ValueType {
    ValueType::Object
  }
}

impl ToNapiValue for JsSerializedLoaderOptions {
  unsafe fn to_napi_value(env: sys::napi_env, val: Self) -> Result<sys::napi_value> {
    let Some(bytes) = val.0.serialized_options.as_deref() else {
      return unsafe { <() as ToNapiValue>::to_napi_value(env, ()) };
    };
    bytes_to_napi_buffer(env, bytes)
  }
}

#[napi(object, object_from_js = false)]
pub struct JsLoaderDescriptor {
  pub loader: String,
  pub r#type: String,
  pub cache: bool,
  #[napi(ts_type = "string | RegExp")]
  pub code_filter: Option<Either<String, rspack_regex::RspackRegex>>,
  pub parallel: Option<Either<bool, RawLoaderParallelOptions>>,
  #[napi(ts_type = "Buffer")]
  pub options_serialized: Option<JsSerializedLoaderOptions>,
}

#[napi(object)]
pub struct JsLoaderItemState {
  pub data: serde_json::Value,
  pub normal_executed: bool,
  pub pitch_executed: bool,
  pub filter_matched: bool,
}

fn into_js_code_filter(value: &CodeFilter) -> Either<String, rspack_regex::RspackRegex> {
  match value {
    CodeFilter::String(value) => Either::A(value.clone()),
    CodeFilter::Regexp(value) => Either::B(value.clone()),
  }
}

fn into_js_parallel(value: LoaderParallelOptions) -> Either<bool, RawLoaderParallelOptions> {
  match value.max_workers {
    Some(max_workers) => Either::B(RawLoaderParallelOptions {
      max_workers: Some(max_workers),
    }),
    None => Either::A(true),
  }
}

impl JsLoaderDescriptor {
  fn from_loader_item(
    value: &rspack_loader_runner::LoaderItem<RunnerContext>,
    include_options: bool,
  ) -> Self {
    let options_serialized = include_options
      .then(|| value.metadata())
      .flatten()
      .filter(|metadata| metadata.serialized_options.is_some())
      .map(|metadata| JsSerializedLoaderOptions(Arc::clone(metadata)));
    Self {
      loader: value.request().to_string(),
      r#type: value.r#type().to_string(),
      cache: value.cache(),
      code_filter: value
        .filter()
        .and_then(|filter| filter.code().map(into_js_code_filter)),
      parallel: value.parallel().map(into_js_parallel),
      options_serialized,
    }
  }
}

impl From<&rspack_loader_runner::LoaderItem<RunnerContext>> for JsLoaderDescriptor {
  fn from(value: &rspack_loader_runner::LoaderItem<RunnerContext>) -> Self {
    Self::from_loader_item(value, false)
  }
}

impl From<&rspack_loader_runner::LoaderItem<RunnerContext>> for JsLoaderItemState {
  fn from(value: &rspack_loader_runner::LoaderItem<RunnerContext>) -> Self {
    Self {
      data: value.data().clone(),
      normal_executed: value.normal_executed(),
      pitch_executed: value.pitch_executed(),
      filter_matched: value.filter_matched(),
    }
  }
}

impl<C> From<&Arc<dyn rspack_core::Loader<C>>> for JsLoaderDescriptor
where
  C: Send,
{
  fn from(loader: &Arc<dyn rspack_core::Loader<C>>) -> Self {
    let identifier = loader.identifier();

    if let Some((r#type, ident)) = identifier.split_once('|') {
      return Self {
        loader: ident.to_string(),
        r#type: r#type.to_string(),
        cache: false,
        code_filter: None,
        parallel: None,
        options_serialized: None,
      };
    }
    Self {
      loader: identifier.to_string(),
      r#type: String::default(),
      cache: false,
      code_filter: None,
      parallel: None,
      options_serialized: None,
    }
  }
}

#[napi(string_enum)]
pub enum JsLoaderState {
  Pitching,
  Normal,
}

impl From<LoaderState> for JsLoaderState {
  fn from(value: LoaderState) -> Self {
    match value {
      LoaderState::Init | LoaderState::ProcessResource | LoaderState::Finished => {
        panic!("Unexpected loader runner state: {value:?}")
      }
      LoaderState::Pitching => JsLoaderState::Pitching,
      LoaderState::Normal => JsLoaderState::Normal,
    }
  }
}

#[napi(object)]
#[derive(Default)]
pub struct JsLoaderDependencies {
  pub file_dependencies: Vec<String>,
  pub context_dependencies: Vec<String>,
  pub missing_dependencies: Vec<String>,
  pub build_dependencies: Vec<String>,
}

impl From<&LoaderDependencies> for JsLoaderDependencies {
  fn from(value: &LoaderDependencies) -> Self {
    Self {
      file_dependencies: value
        .file
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect(),
      context_dependencies: value
        .context
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect(),
      missing_dependencies: value
        .missing
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect(),
      build_dependencies: value
        .build
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect(),
    }
  }
}

impl From<JsLoaderDependencies> for LoaderDependencies {
  fn from(value: JsLoaderDependencies) -> Self {
    Self {
      file: value
        .file_dependencies
        .iter()
        .map(String::as_str)
        .map(Into::into)
        .collect(),
      context: value
        .context_dependencies
        .iter()
        .map(String::as_str)
        .map(Into::into)
        .collect(),
      missing: value
        .missing_dependencies
        .iter()
        .map(String::as_str)
        .map(Into::into)
        .collect(),
      build: value
        .build_dependencies
        .iter()
        .map(String::as_str)
        .map(Into::into)
        .collect(),
    }
  }
}

pub struct OwnedBoxSource(pub BoxSource);

impl TypeName for OwnedBoxSource {
  fn type_name() -> &'static str {
    "JsSourceFromJs"
  }

  fn value_type() -> ValueType {
    ValueType::Object
  }
}

impl ValidateNapiValue for OwnedBoxSource {}

impl FromNapiValue for OwnedBoxSource {
  unsafe fn from_napi_value(env: sys::napi_env, value: sys::napi_value) -> Result<Self> {
    let source = unsafe { JsSourceFromJs::from_napi_value(env, value)? };
    Ok(Self(source.try_into()?))
  }
}

pub struct JsBuildInfoExtras(pub serde_json::Map<String, serde_json::Value>);

impl TypeName for JsBuildInfoExtras {
  fn type_name() -> &'static str {
    "Record<string, any>"
  }

  fn value_type() -> ValueType {
    ValueType::Object
  }
}

impl ValidateNapiValue for JsBuildInfoExtras {}

impl FromNapiValue for JsBuildInfoExtras {
  unsafe fn from_napi_value(env: sys::napi_env, value: sys::napi_value) -> Result<Self> {
    let object = unsafe { Object::from_napi_value(env, value)? };
    Ok(Self(extract_extras_from_jsobject(&object)?))
  }
}

impl ToNapiValue for JsBuildInfoExtras {
  unsafe fn to_napi_value(env: sys::napi_env, val: Self) -> Result<sys::napi_value> {
    let env_wrapper = unsafe { Env::from_raw(env) };
    let mut object = Object::new(&env_wrapper)?;
    for (key, value) in val.0 {
      object.set_named_property(&key, value)?;
    }
    Ok(object.raw())
  }
}

#[napi(object, object_to_js = false)]
pub struct JsEmittedFile {
  pub filename: String,
  #[napi(ts_type = "JsSourceFromJs")]
  pub source: OwnedBoxSource,
  #[napi(ts_type = "AssetInfo | undefined")]
  pub asset_info: Option<AssetInfo>,
}

#[napi(object, object_from_js = false)]
pub struct JsLoaderRunInputs {
  pub resource: String,
  #[napi(js_name = "_module", ts_type = "Module")]
  pub module: ModuleObject,
  #[napi(ts_type = "Readonly<boolean>")]
  pub hot: bool,
  pub loaders: Vec<JsLoaderDescriptor>,
  #[napi(ts_type = "Readonly<JsLoaderState>")]
  pub loader_state: JsLoaderState,
  pub loader_chain_start: u32,
  pub loader_chain_end: u32,
  pub additional_data_needs_serialization: bool,
}

#[napi(object)]
pub struct JsLoaderRunState {
  /// Content maybe empty in pitching stage
  pub content: Either3<String, Buffer, Null>,
  #[napi(ts_type = "any")]
  pub additional_data: Option<ThreadsafeOneShotRef>,
  pub additional_data_serialized: Option<Buffer>,
  pub source_map: Option<Buffer>,
  pub cacheable: bool,
  pub dependencies: JsLoaderDependencies,
  pub added_dependencies: JsLoaderDependencies,
  pub removed_dependencies: JsLoaderDependencies,

  pub items: Vec<JsLoaderItemState>,
  pub loader_index: i32,
}

#[napi(object, object_to_js = false)]
pub struct JsLoaderRunEffects {
  pub error: Option<RspackError>,
  pub diagnostics: Option<Vec<JsRspackDiagnostic>>,
  pub parse_meta: Option<HashMap<String, String>>,
  pub loaders_without_pitch: Option<Vec<String>>,
  pub emitted_files: Option<Vec<JsEmittedFile>>,
  #[napi(ts_type = "Record<string, any>")]
  pub build_info_extras: Option<JsBuildInfoExtras>,
}

#[napi(object, object_from_js = false)]
pub struct JsLoaderRunRequest {
  pub inputs: JsLoaderRunInputs,
  pub state: JsLoaderRunState,
}

#[napi(object, object_to_js = false)]
pub struct JsLoaderRunResult {
  pub state: JsLoaderRunState,
  pub effects: JsLoaderRunEffects,
}

#[napi(object, object_from_js = false)]
pub struct JsWorkerLoaderModule {
  pub r#type: String,
  pub identifier: String,
  pub match_resource: Option<String>,
  pub request: String,
  pub user_request: String,
  pub raw_request: String,
  #[napi(ts_type = "Record<string, any>")]
  pub build_info_extras: Option<JsBuildInfoExtras>,
}

#[napi(object, object_from_js = false)]
pub struct JsWorkerLoaderOutputOptions {
  pub environment: RawEnvironment,
  pub hash_salt: Option<String>,
  pub hash_function: String,
  pub hash_digest: String,
  pub hash_digest_length: u32,
}

#[napi(object, object_from_js = false)]
pub struct JsWorkerLoaderRunInputs {
  #[napi(ts_type = "CompilerId")]
  pub compiler_id: u32,
  #[napi(ts_type = "CompilationId")]
  pub compilation_id: u32,
  pub compiler_thread_id: u32,
  pub resource: String,
  #[napi(ts_type = "Readonly<boolean>")]
  pub hot: bool,
  #[napi(ts_type = "'development' | 'production' | 'none'")]
  pub mode: String,
  pub source_map: bool,
  pub simple_source_map: bool,
  pub root_context: String,
  pub loader_options_serialized: Option<Buffer>,
  pub output_options: JsWorkerLoaderOutputOptions,
  #[napi(js_name = "_module")]
  pub module: JsWorkerLoaderModule,
  pub loaders: Vec<JsLoaderDescriptor>,
  #[napi(ts_type = "Readonly<JsLoaderState>")]
  pub loader_state: JsLoaderState,
  pub loader_chain_start: u32,
  pub loader_chain_end: u32,
}

#[napi(object, object_from_js = false)]
pub struct JsWorkerLoaderRunRequest {
  pub inputs: JsWorkerLoaderRunInputs,
  pub state: JsLoaderRunState,
}

/// V8 bytes owned by the native loader context, independent of any JS env.
pub(super) struct SerializedLoaderData(pub Vec<u8>);

fn mode_to_string(mode: Mode) -> String {
  match mode {
    Mode::Development => "development".to_owned(),
    Mode::Production => "production".to_owned(),
    Mode::None => "none".to_owned(),
  }
}

fn hash_function_to_string(hash_function: HashFunction) -> String {
  match hash_function {
    HashFunction::Xxhash64 => "xxhash64".to_owned(),
    HashFunction::MD4 => "md4".to_owned(),
    HashFunction::SHA256 => "sha256".to_owned(),
  }
}

fn hash_digest_to_string(hash_digest: HashDigest) -> String {
  match hash_digest {
    HashDigest::Hex => "hex".to_owned(),
    HashDigest::Base64 => "base64".to_owned(),
    HashDigest::Base64Url => "base64url".to_owned(),
    HashDigest::Base62 => "base62".to_owned(),
    HashDigest::Base58 => "base58".to_owned(),
    HashDigest::Base52 => "base52".to_owned(),
    HashDigest::Base49 => "base49".to_owned(),
    HashDigest::Base36 => "base36".to_owned(),
    HashDigest::Base32 => "base32".to_owned(),
    HashDigest::Base26 => "base26".to_owned(),
  }
}

fn hash_salt_to_option(hash_salt: &HashSalt) -> Option<String> {
  match hash_salt {
    HashSalt::None => None,
    HashSalt::Salt(salt) => Some(salt.to_string()),
  }
}

fn build_js_loader_run_state(
  cx: &mut LoaderContext<RunnerContext>,
  is_parallel: bool,
) -> rspack_error::Result<JsLoaderRunState> {
  let content = match cx.take_content() {
    Some(Content::String(content)) => Either3::A(content),
    Some(Content::Buffer(content)) => Either3::B(content.into()),
    None => Either3::C(Null),
  };
  let mut data = cx.take_additional_data();
  let (additional_data, additional_data_serialized) = if is_parallel {
    let serialized = data
      .as_mut()
      .and_then(|data| data.remove::<SerializedLoaderData>())
      .map(|data| Buffer::from(data.0));
    let has_reference = data
      .as_mut()
      .and_then(|data| data.remove::<ThreadsafeOneShotRef>())
      .is_some();
    match serialized {
      Some(serialized) => (None, Some(serialized)),
      None if has_reference => {
        return Err(error!(
          "Failed to transfer loader additionalData to a parallel loader: the value is not structured-cloneable"
        ));
      }
      None => (None, None),
    }
  } else {
    match data
      .as_mut()
      .and_then(|data| data.remove::<ThreadsafeOneShotRef>())
    {
      Some(reference) => (Some(reference), None),
      None => (
        None,
        data
          .as_mut()
          .and_then(|data| data.remove::<SerializedLoaderData>())
          .map(|data| Buffer::from(data.0)),
      ),
    }
  };

  Ok(JsLoaderRunState {
    content,
    additional_data,
    additional_data_serialized,
    source_map: cx
      .source_map()
      .map(|v| v.to_json())
      .map(|v| v.into_bytes().into()),
    cacheable: cx.cacheable,
    dependencies: cx.dependencies().as_ref().into(),
    added_dependencies: cx.added_dependencies().into(),
    removed_dependencies: cx.removed_dependencies().into(),
    items: cx.loader_items.iter().map(Into::into).collect(),
    loader_index: cx.loader_index,
  })
}

impl JsLoaderRunRequest {
  pub(super) fn try_from_loader_context(
    cx: &mut LoaderContext<RunnerContext>,
    execution_span: std::ops::Range<usize>,
    additional_data_needs_serialization: bool,
  ) -> rspack_error::Result<Self> {
    let state = build_js_loader_run_state(cx, false)?;
    Ok(Self {
      inputs: JsLoaderRunInputs {
        resource: cx.resource_data.resource().to_owned(),
        module: ModuleObject::with_mut(cx.context.module.as_mut(), cx.context.compiler_id),
        hot: cx.hot,
        loaders: cx.loader_items.iter().map(Into::into).collect(),
        loader_state: cx.state().into(),
        loader_chain_start: execution_span.start as u32,
        loader_chain_end: execution_span.end as u32,
        additional_data_needs_serialization,
      },
      state,
    })
  }
}

impl JsWorkerLoaderRunRequest {
  pub(super) fn try_from_loader_context(
    cx: &mut LoaderContext<RunnerContext>,
    execution_span: std::ops::Range<usize>,
    compiler_thread_id: u32,
    compiler_loader_options: Option<&[u8]>,
  ) -> rspack_error::Result<Self> {
    let state = build_js_loader_run_state(cx, true)?;
    let source_map_kind = cx.context.module.get_source_map_kind();
    let source_map = source_map_kind.source_map();
    let simple_source_map = source_map_kind.simple_source_map();
    let options = &cx.context.options;
    let output = &options.output;
    let module = &cx.context.module;
    let extras = &module.build_info().extras;
    let build_info_extras = (!extras.is_empty()).then(|| JsBuildInfoExtras(extras.clone()));
    let loader_options_serialized =
      compiler_loader_options.map(|bytes| Buffer::from(bytes.to_vec()));
    Ok(Self {
      inputs: JsWorkerLoaderRunInputs {
        compiler_id: cx.context.compiler_id.as_u32(),
        compilation_id: cx.context.compilation_id.0,
        compiler_thread_id,
        resource: cx.resource_data.resource().to_owned(),
        hot: cx.hot,
        mode: mode_to_string(options.mode),
        source_map,
        simple_source_map,
        root_context: options.context.as_str().to_owned(),
        loader_options_serialized,
        output_options: JsWorkerLoaderOutputOptions {
          environment: RawEnvironment::from(&output.environment),
          hash_salt: hash_salt_to_option(&output.hash_salt),
          hash_function: hash_function_to_string(output.hash_function),
          hash_digest: hash_digest_to_string(output.hash_digest),
          hash_digest_length: output.hash_digest_length as u32,
        },
        module: JsWorkerLoaderModule {
          r#type: module.module_type().as_str().to_owned(),
          identifier: module.identifier().as_str().to_owned(),
          match_resource: module
            .match_resource()
            .map(|resource| resource.resource().to_owned()),
          request: module.request().to_owned(),
          user_request: module.user_request().to_owned(),
          raw_request: module.raw_request().to_owned(),
          build_info_extras,
        },
        loaders: cx
          .loader_items
          .iter()
          .enumerate()
          .map(|(index, item)| {
            JsLoaderDescriptor::from_loader_item(item, execution_span.contains(&index))
          })
          .collect(),
        loader_state: cx.state().into(),
        loader_chain_start: execution_span.start as u32,
        loader_chain_end: execution_span.end as u32,
      },
      state,
    })
  }
}
