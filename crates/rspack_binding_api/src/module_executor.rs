use napi::{Env, JsValue, bindgen_prelude::*};
use napi_derive::napi;
use rspack_core::{ModuleExecutorHandle, ModuleIdentifier};
use rspack_tasks::within_compiler_context;

use crate::{
  compilation::JsExecuteModuleResult,
  compiler_scoped_tsfn::CompilerScopedTsFnManager,
  error::{ErrorCode, RspackError},
  filename::JsFilename,
  utils::{CallbackError, callbackify},
};

#[allow(clippy::too_many_arguments)]
#[napi(
  ts_args_type = "handle: ExternalObject<'ModuleExecutorHandle'>, request: string, layer: string | undefined, publicPath: JsFilename | undefined, baseUri: string | undefined, originalModule: string, originalModuleContext: string | undefined | null, callback: (err?: Error, res?: JsExecuteModuleResult) => void"
)]
pub fn import_module<'a>(
  env: &'a Env,
  handle: &External<ModuleExecutorHandle>,
  request: String,
  layer: Option<String>,
  public_path: Option<Unknown<'a>>,
  base_uri: Option<String>,
  original_module: String,
  original_module_context: Option<String>,
  callback: Function<'static>,
) -> Result<(), ErrorCode> {
  let (tsfn_manager, public_path) = if let Some(public_path) = public_path {
    let tsfn_manager = CompilerScopedTsFnManager::new();
    let public_path = tsfn_manager
      .scope(|| unsafe { JsFilename::from_napi_value(env.raw(), public_path.raw()) })
      .map_err(|err| napi::Error::new(err.status.into(), err.reason))?;
    (Some(tsfn_manager), Some(public_path.into()))
  } else {
    (None, None)
  };
  let handle = (**handle).clone();
  let compiler_context = handle.compiler_context().clone();
  callbackify(
    callback,
    within_compiler_context(compiler_context, async move {
      let res = handle
        .import_module(
          request,
          layer,
          public_path,
          base_uri,
          original_module_context.map(rspack_core::Context::from),
          ModuleIdentifier::from(original_module),
        )
        .await
        .map_err(|error| CallbackError::from_diagnostic(error, false))?;

      let js_result = JsExecuteModuleResult {
        cacheable: res.cacheable,
        file_dependencies: res
          .file_dependencies
          .into_iter()
          .map(|dependency| dependency.as_str().to_owned())
          .collect(),
        context_dependencies: res
          .context_dependencies
          .into_iter()
          .map(|dependency| dependency.as_str().to_owned())
          .collect(),
        build_dependencies: res
          .build_dependencies
          .into_iter()
          .map(|dependency| dependency.as_str().to_owned())
          .collect(),
        missing_dependencies: res
          .missing_dependencies
          .into_iter()
          .map(|dependency| dependency.as_str().to_owned())
          .collect(),
        id: res.id,
        errors: res
          .errors
          .iter()
          .map(RspackError::from_module_diagnostic)
          .collect::<napi::Result<Vec<_>>>()
          .map_err(|err| napi::Error::new(err.status.into(), err.reason))?,
      };
      Ok(js_result)
    }),
    Some(move |_: &Env, _: &mut _| {
      drop(tsfn_manager);
    }),
  )
}
