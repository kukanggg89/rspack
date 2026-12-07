use std::{fmt::Debug, sync::Arc};

use napi::{JsValue, bindgen_prelude::*};
use rspack_core::{
  Filename, FilenameFn, LocalFilenameFn, ModuleExecutorHandle, ModuleIdentifier, PathData,
  PublicPath, ResolverFactory,
};
use rspack_error::{Result, error};
use rspack_napi::threadsafe_function::{DynThreadsafeFunction, ThreadsafeFunction};
use rspack_tasks::within_compiler_context;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::{
  asset::AssetInfo,
  compilation::JsExecuteModuleResult,
  error::{RspackError, RspackResultToNapiResultExt},
  options::raw_resolve::{
    RawResolveOptionsWithDependencyType, normalize_raw_resolve_options_with_dependency_type,
  },
  path_data::JsPathData,
  plugins::js_loader::{JsLoaderRunResult, JsWorkerLoaderRunRequest},
  resolver::JsResolver,
  utils::{CallbackError, callbackify},
};

pub(crate) enum JsTask {
  Loader(LoaderTask),
}

impl JsTask {
  pub(super) async fn run(self, worker: &DynThreadsafeFunction, cancel: CancellationToken) {
    match self {
      Self::Loader(task) => task.run(worker, cancel).await,
    }
  }

  pub(super) fn fail(self, message: &str) {
    match self {
      Self::Loader(task) => task.fail(message),
    }
  }
}

pub(crate) struct LoaderTask {
  pub request: JsWorkerLoaderRunRequest,
  pub resolver_factory: Arc<ResolverFactory>,
  pub module_executor: Option<ModuleExecutorHandle>,
  pub result: oneshot::Sender<Result<JsLoaderRunResult>>,
}

struct JsLoaderTask {
  request: JsWorkerLoaderRunRequest,
  resolver_factory: Arc<ResolverFactory>,
  module_executor: Option<ModuleExecutorHandle>,
  cancel: CancellationToken,
}

struct WorkerFilenameFn(ThreadsafeFunction<FnArgs<(JsPathData, Option<AssetInfo>)>, String>);

impl Debug for WorkerFilenameFn {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.debug_struct("WorkerFilenameFn").finish()
  }
}

#[async_trait::async_trait]
impl LocalFilenameFn for WorkerFilenameFn {
  async fn call(
    &self,
    path_data: &PathData,
    asset_info: Option<&rspack_core::AssetInfo>,
  ) -> rspack_error::Result<String> {
    self
      .0
      .call_with_sync(
        (
          JsPathData::from_worker_path_data(*path_data),
          asset_info.cloned().map(AssetInfo::from),
        )
          .into(),
      )
      .await
  }
}

impl FilenameFn for WorkerFilenameFn {}

fn parse_worker_public_path(env: &Env, value: Unknown<'_>) -> napi::Result<Option<PublicPath>> {
  match value.get_type()? {
    ValueType::Undefined | ValueType::Null => Ok(None),
    ValueType::String => {
      let s = unsafe { String::from_napi_value(env.raw(), value.raw()) }?;
      Ok(Some(PublicPath::from(s)))
    }
    ValueType::Function => {
      let tsfn: ThreadsafeFunction<FnArgs<(JsPathData, Option<AssetInfo>)>, String> =
        unsafe { ThreadsafeFunction::from_napi_value(env.raw(), value.raw()) }?;
      let filename_fn: Arc<dyn FilenameFn> = Arc::new(WorkerFilenameFn(tsfn));
      Ok(Some(PublicPath::Filename(Filename::from(filename_fn))))
    }
    _ => Err(napi::Error::new(
      Status::InvalidArg,
      "Expected publicPath to be a string or function",
    )),
  }
}

impl ToNapiValue for JsLoaderTask {
  unsafe fn to_napi_value(env: sys::napi_env, val: Self) -> napi::Result<sys::napi_value> {
    if val.cancel.is_cancelled() {
      return Err(Error::from_reason("JS task subscription has closed"));
    }
    let env = unsafe { Env::from_raw(env) };
    let mut task = Object::new(&env)?;
    task.set("type", "loader")?;
    task.set("request", val.request)?;

    let factory = val.resolver_factory;
    let get_resolver = env.create_function_from_closure::<(), JsResolver, _>(
      "getResolver",
      move |call: FunctionCallContext| {
        let raw = if call.length() > 0 {
          call.get::<Option<RawResolveOptionsWithDependencyType>>(0)?
        } else {
          None
        };
        let options =
          normalize_raw_resolve_options_with_dependency_type(raw, false).to_napi_result()?;
        Ok(JsResolver::new(factory.get(options)))
      },
    )?;
    task.set("getResolver", get_resolver)?;

    let module_executor = val.module_executor;
    let import_module = env.create_function_from_closure::<(), (), _>(
      "importModule",
      move |call: FunctionCallContext| -> napi::Result<()> {
        let request = call.get::<String>(0)?;
        let layer = call.get::<Option<String>>(1)?;
        let public_path = call.get::<Option<Unknown>>(2)?;
        let base_uri = call.get::<Option<String>>(3)?;
        let original_module = call.get::<String>(4)?;
        let original_module_context = call.get::<Option<String>>(5)?;
        let callback = call.get::<Function<'static>>(6)?;

        let public_path = match public_path {
          Some(value) => parse_worker_public_path(call.env, value)?,
          None => None,
        };
        let Some(module_executor) = module_executor.clone() else {
          return Err(napi::Error::from_reason(
            "Module executor is not available for this loader task",
          ));
        };
        let compiler_context = module_executor.compiler_context().clone();
        callbackify(
          callback,
          within_compiler_context(compiler_context, async move {
            let res = module_executor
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
                .map(|dependency| dependency.to_string_lossy().into_owned())
                .collect(),
              context_dependencies: res
                .context_dependencies
                .into_iter()
                .map(|dependency| dependency.to_string_lossy().into_owned())
                .collect(),
              build_dependencies: res
                .build_dependencies
                .into_iter()
                .map(|dependency| dependency.to_string_lossy().into_owned())
                .collect(),
              missing_dependencies: res
                .missing_dependencies
                .into_iter()
                .map(|dependency| dependency.to_string_lossy().into_owned())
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
    task.set("importModule", import_module)?;

    Ok(task.raw())
  }
}

impl LoaderTask {
  async fn run(self, worker: &DynThreadsafeFunction, cancel: CancellationToken) {
    let Self {
      request,
      resolver_factory,
      module_executor,
      result,
    } = self;
    let outcome = worker
      .call_with_promise(JsLoaderTask {
        request,
        resolver_factory,
        module_executor,
        cancel,
      })
      .await;
    let _ = result.send(outcome);
  }

  fn fail(self, message: &str) {
    let _ = self.result.send(Err(error!("{message}")));
  }
}
