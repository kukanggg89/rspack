use napi::{Env, JsValue, ValueType, bindgen_prelude::*, sys};
use napi_derive::napi;
use rspack_core::{ModuleExecutorHandle, ModuleIdentifier};
use rspack_tasks::within_compiler_context;

use crate::{
  error::RspackError,
  filename::{UnscopedJsFilename, public_path_from_unscoped_filename},
  utils::{CallbackError, callbackify},
};

pub(crate) struct JsImportModule(ModuleExecutorHandle);

impl JsImportModule {
  pub(crate) fn new(handle: ModuleExecutorHandle) -> Self {
    Self(handle)
  }
}

impl TypeName for JsImportModule {
  fn type_name() -> &'static str {
    "Function"
  }

  fn value_type() -> ValueType {
    ValueType::Function
  }
}

impl ToNapiValue for JsImportModule {
  unsafe fn to_napi_value(env: sys::napi_env, val: Self) -> napi::Result<sys::napi_value> {
    let env = Env::from_raw(env);
    let handle = val.0;
    let import_module = env.create_function_from_closure::<(), (), _>(
      "importModule",
      move |call: FunctionCallContext| -> napi::Result<()> {
        let request = call.get::<String>(0)?;
        let layer = call.get::<Option<String>>(1)?;
        let public_path = call
          .get::<Option<UnscopedJsFilename>>(2)?
          .map(public_path_from_unscoped_filename);
        let base_uri = call.get::<Option<String>>(3)?;
        let original_module = call.get::<String>(4)?;
        let original_module_context = call.get::<Option<String>>(5)?;
        let callback = call.get::<Function<'static>>(6)?;

        let handle = handle.clone();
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
          None::<fn(&Env, &mut _)>,
        )
        .map_err(|err| napi::Error::from_reason(err.reason))
      },
    )?;
    Ok(import_module.raw())
  }
}

#[napi(object)]
pub struct JsExecuteModuleResult {
  pub file_dependencies: Vec<String>,
  pub context_dependencies: Vec<String>,
  pub build_dependencies: Vec<String>,
  pub missing_dependencies: Vec<String>,
  pub cacheable: bool,
  pub id: u32,
  pub errors: Vec<RspackError>,
}
