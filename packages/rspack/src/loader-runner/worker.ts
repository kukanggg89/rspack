import fs from 'node:fs';
import {
  MessageChannel,
  type MessagePort,
  postMessageToThread,
  receiveMessageOnPort,
  threadId,
} from 'node:worker_threads';

import {
  beginJsTaskImport,
  type CompilationId,
  type CompilerId,
  endJsTaskImport,
  getJsTaskSubscription,
  isCompilerThreadAlive,
  type JsLoaderDescriptor,
  type JsLoaderItemState,
  type JsLoaderRunEffects,
  type JsLoaderRunResult,
  registerJsTaskRunner,
} from '@rspack/binding';
import { RawSource } from 'webpack-sources';
import { pickCustomBuildInfoFields } from '../BuildInfo';
import type { Compiler } from '../Compiler';
import { getRawResolve } from '../config/adapterResolve';
import type { Diagnostic, LoaderContext } from '../config/adapterRuleUse';
import type { Mode } from '../config/types';
import { Logger } from '../logging/Logger';
import type { NormalModule } from '../NormalModule';
import { Resolver } from '../Resolver';
import type { ResolveOptionsWithDependencyType } from '../ResolverFactory';
import * as swc from '../swc';
import { cleverMerge } from '../util/cleverMerge';
import { createHash } from '../util/createHash';
import { absolutify, contextify } from '../util/identifier';
import { SourceAdapter } from '../util/source';
import {
  BRIDGE_CONNECT_KEY,
  deserializeError,
  deserializeLoaderValue,
  isWorkerResponseErrorMessage,
  isWorkerResponseMessage,
  RequestType,
  readAdditionalData,
  type WorkerError,
  type WorkerLogEntry,
  type WorkerMessage,
  type WorkerRequestMessage,
  type WorkerRequestSyncMessage,
  type WorkerResponseErrorMessage,
  type WorkerResponseMessage,
  writeWorkerAdditionalData,
} from './protocol';
import {
  createEmittedFileSource,
  executeLoaderChain,
  initCommonLoaderContext,
  LoaderObject,
  type LoaderObjectOptions,
  normalizeExecutionError,
} from './shared';
import { loadLoader } from './utils';

type WorkerLoaderTask = Parameters<
  Parameters<typeof registerJsTaskRunner>[0]
>[0];
type WorkerJsFilename = Parameters<WorkerLoaderTask['importModule']>[2];

interface CompilerWorkerCache {
  compilationId: CompilationId;
  parseCache: object;
  ruleOptions: Map<string, LoaderObjectOptions | undefined>;
  compilerLoaderOptionsLoaded: boolean;
  compilerLoaderOptions: Record<string, unknown> | undefined;
  defaultResolver: Resolver | undefined;
  resolversByOptions: WeakMap<ResolveOptionsWithDependencyType, Resolver>;
  resolversByIdent: Map<string, Resolver>;
}

const MAX_COMPILER_CACHE = 64;
const compilerCaches = new Map<CompilerId, CompilerWorkerCache>();

const keepRegExpInCacheKey = (_key: string, value: unknown) =>
  value instanceof RegExp ? { regexp: String(value) } : value;

function getCompilerWorkerCache(
  compilerId: CompilerId,
  compilationId: CompilationId,
): CompilerWorkerCache {
  const existing = compilerCaches.get(compilerId);
  if (existing) {
    // Refresh insertion order for LRU eviction.
    compilerCaches.delete(compilerId);
    compilerCaches.set(compilerId, existing);
    if (existing.compilationId !== compilationId) {
      existing.compilationId = compilationId;
      existing.parseCache = {};
      existing.ruleOptions.clear();
      existing.defaultResolver = undefined;
      existing.resolversByOptions = new WeakMap();
      existing.resolversByIdent.clear();
    }
    return existing;
  }

  const created: CompilerWorkerCache = {
    compilationId,
    parseCache: {},
    ruleOptions: new Map(),
    compilerLoaderOptionsLoaded: false,
    compilerLoaderOptions: undefined,
    defaultResolver: undefined,
    resolversByOptions: new WeakMap(),
    resolversByIdent: new Map(),
  };
  compilerCaches.set(compilerId, created);
  if (compilerCaches.size > MAX_COMPILER_CACHE) {
    const oldest = compilerCaches.keys().next().value;
    if (oldest !== undefined) {
      compilerCaches.delete(oldest);
    }
  }
  return created;
}

function getWorkerResolver(
  compilerCache: CompilerWorkerCache,
  getNativeResolver: WorkerLoaderTask['getResolver'],
  options?: ResolveOptionsWithDependencyType,
): Resolver {
  if (!options) {
    return (compilerCache.defaultResolver ??= new Resolver(
      getNativeResolver(),
    ));
  }
  const direct = compilerCache.resolversByOptions.get(options);
  if (direct) return direct;

  const key = JSON.stringify(options, keepRegExpInCacheKey);
  const existing = compilerCache.resolversByIdent.get(key);
  if (existing) {
    compilerCache.resolversByOptions.set(options, existing);
    return existing;
  }

  const { dependencyType, resolveToContext, ...resolve } = options;
  const resolver = new Resolver(
    getNativeResolver({
      ...getRawResolve(resolve),
      dependencyType,
      resolveToContext,
    }),
  );
  compilerCache.resolversByOptions.set(options, resolver);
  compilerCache.resolversByIdent.set(key, resolver);
  return resolver;
}

class WorkerRpcChannel {
  readonly #port: MessagePort;
  readonly #isPeerAlive: () => boolean;
  #workerSyncPort: MessagePort | undefined;
  #nextId = 1;
  #pending = new Map<number, (err: WorkerError | null, data: any) => void>();
  #closed = false;

  constructor(port: MessagePort, isPeerAlive: () => boolean = () => true) {
    this.#port = port;
    this.#isPeerAlive = isPeerAlive;
    port.on('message', (message: WorkerMessage) => {
      if (isWorkerResponseMessage(message)) {
        const callback = this.#pending.get(message.id);
        if (callback) {
          this.#pending.delete(message.id);
          callback(null, message.data);
        } else {
          throw new Error(
            `No callback found for response with id ${message.id}`,
          );
        }
      } else if (isWorkerResponseErrorMessage(message)) {
        const callback = this.#pending.get(message.id);
        if (callback) {
          this.#pending.delete(message.id);
          callback(deserializeError(message.error), undefined);
        } else {
          throw new Error(
            `No callback found for response with id ${message.id}`,
          );
        }
      }
    });
    port.once('close', () => {
      this.close();
    });
    // Register after `on('message')` because attaching a message listener refs the port.
    port.unref();
  }

  get isClosed(): boolean {
    return this.#closed;
  }

  close(): void {
    if (this.#closed) return;
    this.#closed = true;
    const closedError = new Error('Loader worker RPC channel closed');
    for (const callback of this.#pending.values()) {
      callback(closedError as WorkerError, undefined);
    }
    this.#pending.clear();
    this.#workerSyncPort?.close();
    this.#workerSyncPort = undefined;
    this.#port.close();
  }

  sendRequest<T = any>(
    compilerId: CompilerId,
    compilationId: CompilationId,
    requestType: RequestType,
    ...data: any[]
  ): Promise<T> {
    if (this.#closed) {
      return Promise.reject(new Error('Loader worker RPC channel closed'));
    }
    const id = this.#nextId++;
    return new Promise<T>((resolve, reject) => {
      this.#pending.set(id, (err, res) => {
        if (err) reject(err);
        else resolve(res);
      });
      try {
        this.#port.postMessage({
          type: 'request',
          id,
          compilerId,
          compilationId,
          requestType,
          data,
        } satisfies WorkerRequestMessage);
      } catch (error) {
        this.#pending.delete(id);
        reject(error);
      }
    });
  }

  sendRequestSync<T = any>(
    compilerId: CompilerId,
    compilationId: CompilationId,
    requestType: RequestType,
    ...data: any[]
  ): T {
    if (this.#closed || !this.#isPeerAlive()) {
      this.close();
      throw new Error(
        'Compiler thread exited while waiting for loader RPC response',
      );
    }
    const id = this.#nextId++;
    const sharedBuffer = new SharedArrayBuffer(8);
    const sharedBufferView = new Int32Array(sharedBuffer);
    const request: WorkerRequestSyncMessage = {
      type: 'request-sync',
      id,
      compilerId,
      compilationId,
      requestType,
      data,
      sharedBuffer,
    };
    if (this.#workerSyncPort) {
      this.#port.postMessage(request);
    } else {
      const { port1, port2 } = new MessageChannel();
      port1.unref();
      request.responsePort = port2;
      try {
        this.#port.postMessage(request, [port2]);
      } catch (error) {
        port1.close();
        port2.close();
        throw error;
      }
      this.#workerSyncPort = port1;
    }

    for (;;) {
      const status = Atomics.wait(sharedBufferView, 0, 0, 10);
      if (status === 'ok' || status === 'not-equal') {
        break;
      }
      if (status === 'timed-out') {
        if (this.#closed || !this.#isPeerAlive()) {
          this.close();
          throw new Error(
            'Compiler thread exited while waiting for loader RPC response',
          );
        }
        continue;
      }
      throw new Error(`Internal error: Atomics.wait() failed: ${status}`);
    }

    const received = receiveMessageOnPort(this.#workerSyncPort);
    if (!received) {
      throw new Error('Loader worker sync RPC port closed before response');
    }
    const message = received.message as
      WorkerResponseMessage | WorkerResponseErrorMessage;
    if (id !== message.id) {
      throw new Error(`Unexpected response id: ${message.id}, expected: ${id}`);
    }
    if (isWorkerResponseMessage(message)) {
      return message.data;
    }
    throw deserializeError(message.error);
  }
}

let parentThreadId = 0;
let parentChannel: WorkerRpcChannel | undefined;
const compilerChannels = new Map<number, WorkerRpcChannel>();
const connectingChannels = new Map<number, Promise<WorkerRpcChannel>>();

async function getCompilerChannel(
  compilerThreadId: number,
): Promise<WorkerRpcChannel> {
  if (compilerThreadId === parentThreadId) {
    return parentChannel!;
  }
  const cached = compilerChannels.get(compilerThreadId);
  if (cached && !cached.isClosed) {
    return cached;
  }
  const connecting = connectingChannels.get(compilerThreadId);
  if (connecting) {
    return connecting;
  }

  const connect = (async () => {
    const { port1, port2 } = new MessageChannel();
    const channel = new WorkerRpcChannel(port1, () =>
      isCompilerThreadAlive(compilerThreadId),
    );
    port1.once('close', () => {
      if (compilerChannels.get(compilerThreadId) === channel) {
        compilerChannels.delete(compilerThreadId);
      }
    });
    try {
      await postMessageToThread(
        compilerThreadId,
        {
          [BRIDGE_CONNECT_KEY]: true,
          workerThreadId: threadId,
          port: port2,
        },
        [port2],
      );
      compilerChannels.set(compilerThreadId, channel);
      return channel;
    } catch (error) {
      channel.close();
      throw error;
    } finally {
      connectingChannels.delete(compilerThreadId);
    }
  })();
  connectingChannels.set(compilerThreadId, connect);
  return connect;
}

function createWorkerLoaderObject(
  descriptor: JsLoaderDescriptor,
  itemState: JsLoaderItemState,
  inChain: boolean,
  compilerCache: CompilerWorkerCache,
): LoaderObject {
  return new LoaderObject(descriptor, itemState, {
    parseCache: compilerCache.parseCache,
    defineIdentOptions(loaderObj, ident) {
      if (!inChain) {
        loaderObj.options = undefined;
        return;
      }
      let optionsLoaded = false;
      let cachedOptions: LoaderObjectOptions | undefined;
      Object.defineProperty(loaderObj, 'options', {
        enumerable: true,
        configurable: true,
        get() {
          if (!optionsLoaded) {
            if (ident === '[[missing ident]]') {
              throw new Error(
                'No ident is provided by referenced loader. ' +
                  'When using a function for Rule.use in config you need to ' +
                  "provide an 'ident' property for referenced loader options.",
              );
            }
            if (compilerCache.ruleOptions.has(ident)) {
              cachedOptions = compilerCache.ruleOptions.get(ident);
            } else {
              cachedOptions =
                descriptor.optionsSerialized !== undefined
                  ? (deserializeLoaderValue(
                      descriptor.optionsSerialized,
                    ) as LoaderObjectOptions)
                  : undefined;
              compilerCache.ruleOptions.set(ident, cachedOptions);
            }
            optionsLoaded = true;
          }
          return cachedOptions;
        },
        set(value: LoaderObjectOptions | undefined) {
          cachedOptions = value;
          optionsLoaded = true;
        },
      });
    },
  });
}

async function executeWorkerLoaders(
  task: WorkerLoaderTask,
): Promise<JsLoaderRunResult> {
  const { inputs, state } = task.request;
  const {
    compilerId,
    compilationId,
    compilerThreadId,
    resource,
    hot,
    mode,
    sourceMap,
    simpleSourceMap,
    rootContext,
    outputOptions,
    _module,
    loaderState,
    loaderChainStart,
    loaderChainEnd,
  } = inputs;

  const compilerCache = getCompilerWorkerCache(compilerId, compilationId);
  const channel = await getCompilerChannel(compilerThreadId);
  const effects: JsLoaderRunEffects = {};
  const pendingLogs: WorkerLogEntry[] = [];
  const pendingAsync: Promise<unknown>[] = [];

  const baseContext = {
    async: undefined as any,
    callback: undefined as any,
  } as LoaderContext & Record<string, unknown>;

  const getCompilerLoaderOptions = (): Record<string, unknown> | undefined => {
    if (!compilerCache.compilerLoaderOptionsLoaded) {
      compilerCache.compilerLoaderOptions = inputs.loaderOptionsSerialized
        ? (deserializeLoaderValue(inputs.loaderOptionsSerialized) as Record<
            string,
            unknown
          >)
        : undefined;
      compilerCache.compilerLoaderOptionsLoaded = true;
    }
    return compilerCache.compilerLoaderOptions;
  };

  const loaderContext = new Proxy(baseContext, {
    get(target, prop, receiver) {
      if (Reflect.has(target, prop)) {
        return Reflect.get(target, prop, receiver);
      }
      if (typeof prop === 'string' && prop !== 'then') {
        const loaderOptions = getCompilerLoaderOptions();
        return loaderOptions?.[prop];
      }
      return Reflect.get(target, prop, receiver);
    },
    has(target, prop) {
      if (Reflect.has(target, prop)) {
        return true;
      }
      if (typeof prop === 'string' && prop !== 'then') {
        const loaderOptions = getCompilerLoaderOptions();
        return loaderOptions ? prop in loaderOptions : false;
      }
      return false;
    },
  }) as LoaderContext;

  const loaders = inputs.loaders.map((descriptor, index) =>
    createWorkerLoaderObject(
      descriptor,
      state.items[index],
      index >= loaderChainStart && index < loaderChainEnd,
      compilerCache,
    ),
  );

  const { contextDirectory, getDependencies } = initCommonLoaderContext(
    baseContext,
    loaderContext,
    {
      resource,
      hot,
      mode: mode as Mode,
      sourceMap,
      rootContext,
      loaders,
      state,
      effects,
      getResolver(options) {
        return getWorkerResolver(compilerCache, task.getResolver, options);
      },
      importModuleNative(
        request,
        layer,
        publicPath,
        baseUri,
        originalModule,
        originalModuleContext,
        callback,
      ) {
        const permit = beginJsTaskImport();
        let finished = false;
        const finish = () => {
          if (!finished) {
            finished = true;
            endJsTaskImport(permit);
          }
        };
        try {
          task.importModule(
            request,
            layer,
            publicPath as WorkerJsFilename,
            baseUri,
            originalModule,
            originalModuleContext,
            (err, res) => {
              finish();
              callback(err, res);
            },
          );
        } catch (error) {
          finish();
          throw error;
        }
      },
      async takeModuleExecutionResult(id, isError) {
        const result = await channel.sendRequest<unknown>(
          compilerId,
          compilationId,
          RequestType.TakeModuleExecutionResult,
          id,
          isError,
        );
        if (
          isError &&
          result &&
          typeof result === 'object' &&
          'error' in result &&
          (result as { error?: WorkerError }).error
        ) {
          return deserializeError((result as { error: WorkerError }).error);
        }
        return result;
      },
      getModuleIdentifier: () => _module.identifier,
    },
  );

  baseContext.parallel = true;
  baseContext.fs = fs as unknown as LoaderContext['fs'];

  const createWorkerLogger = (name: string | (() => string)): Logger => {
    if (!name) {
      throw new TypeError('Compilation.getLogger(name) called without a name');
    }
    let logName = name;
    const resolveLogName = (): string => {
      if (typeof logName === 'function') {
        logName = logName();
        if (!logName) {
          throw new TypeError(
            'Compilation.getLogger(name) called with a function not returning a name',
          );
        }
      }
      return logName;
    };
    return new Logger(
      (type, args) => {
        pendingLogs.push({
          name: resolveLogName(),
          type,
          args,
        });
      },
      (childName): Logger => {
        if (typeof logName === 'function' || typeof childName === 'function') {
          let normalizedChildName = childName;
          return createWorkerLogger(() => {
            const parentName = resolveLogName();
            if (typeof normalizedChildName === 'function') {
              normalizedChildName = normalizedChildName();
              if (!normalizedChildName) {
                throw new TypeError(
                  'Logger.getChildLogger(name) called with a function not returning a name',
                );
              }
            }
            return `${parentName}/${normalizedChildName}`;
          });
        }
        return createWorkerLogger(`${logName}/${childName}`);
      },
    );
  };

  baseContext.getLogger = function getLogger(name?: string) {
    return createWorkerLogger([name, resource].filter(Boolean).join('|'));
  } as LoaderContext['getLogger'];

  baseContext.emitFile = function emitFile(
    name,
    content,
    sourceMapArg?,
    assetInfo?,
  ) {
    const source = createEmittedFileSource(
      name,
      content,
      sourceMapArg,
      contextDirectory,
      loaderContext.sourceMap,
      simpleSourceMap,
    );
    (effects.emittedFiles ??= []).push({
      filename: name,
      source: SourceAdapter.toBinding(source ?? new RawSource(content)),
      assetInfo,
    });
  };

  baseContext.experiments = {
    emitDiagnostic(diagnostic: Diagnostic) {
      pendingAsync.push(
        channel.sendRequest(
          compilerId,
          compilationId,
          RequestType.EmitDiagnostic,
          diagnostic,
          _module.identifier,
        ),
      );
    },
  };

  let absolutifyRequest: ReturnType<typeof absolutify.bindCache> | undefined;
  let contextifyRequest: ReturnType<typeof contextify.bindCache> | undefined;

  baseContext.utils = {
    absolutify: (context, request) => {
      absolutifyRequest ??= absolutify.bindCache(undefined);
      return absolutifyRequest(context, request);
    },
    contextify: (context, request) => {
      contextifyRequest ??= contextify.bindCache(undefined);
      return contextifyRequest(context, request);
    },
    createHash: (type) => {
      return createHash(type || outputOptions.hashFunction);
    },
  };

  baseContext._compiler = {
    options: {
      experiments: {
        css: true,
      },
    },
    rspack: {
      experiments: {
        swc,
      },
    },
    webpack: {
      util: {
        createHash,
        cleverMerge,
      },
    },
  } as unknown as LoaderContext['_compiler'];

  const workerCompilation = {
    get hash(): string | null {
      return channel.sendRequestSync<string | null>(
        compilerId,
        compilationId,
        RequestType.CompilationGetHash,
      );
    },
    options: {
      output: {
        environment: outputOptions.environment,
      },
    },
    outputOptions: {
      hashSalt: outputOptions.hashSalt,
      hashFunction: outputOptions.hashFunction,
      hashDigest: outputOptions.hashDigest,
      hashDigestLength: outputOptions.hashDigestLength,
    },
    getPath(filename: any, data: Record<string, any> = {}) {
      if (!data.hash) {
        data = {
          hash: workerCompilation.hash ?? undefined,
          ...data,
        };
      }
      const template =
        typeof filename === 'function' ? filename(data) : filename;
      return channel.sendRequestSync<string>(
        compilerId,
        compilationId,
        RequestType.CompilationGetPath,
        template,
        data,
      );
    },
    getPathWithInfo(filename: any, data: Record<string, any> = {}) {
      if (!data.hash) {
        data = {
          hash: workerCompilation.hash ?? undefined,
          ...data,
        };
      }
      const info: Record<string, any> = {};
      const template =
        typeof filename === 'function' ? filename(data, info) : filename;
      const result = channel.sendRequestSync<{
        path: string;
        info: Record<string, any>;
      }>(
        compilerId,
        compilationId,
        RequestType.CompilationGetPathWithInfo,
        template,
        data,
        typeof filename === 'function' ? info : undefined,
      );
      Object.assign(info, result.info);
      return { path: result.path, info };
    },
    getAssetPath(filename: any, data: Record<string, any> = {}) {
      const template =
        typeof filename === 'function' ? filename(data) : filename;
      return channel.sendRequestSync<string>(
        compilerId,
        compilationId,
        RequestType.CompilationGetAssetPath,
        template,
        data,
      );
    },
    getAssetPathWithInfo(filename: any, data: Record<string, any> = {}) {
      const info: Record<string, any> = {};
      const template =
        typeof filename === 'function' ? filename(data, info) : filename;
      const result = channel.sendRequestSync<{
        path: string;
        info: Record<string, any>;
      }>(
        compilerId,
        compilationId,
        RequestType.CompilationGetAssetPathWithInfo,
        template,
        data,
        typeof filename === 'function' ? info : undefined,
      );
      Object.assign(info, result.info);
      return { path: result.path, info };
    },
  };
  baseContext._compilation =
    workerCompilation as unknown as LoaderContext['_compilation'];

  let buildInfoDirty = false;
  let workerBuildInfoTarget: Record<string, unknown> | undefined;
  let workerBuildInfoProxy: Record<string, unknown> | undefined;
  const buildInfoNestedProxies = new WeakMap<object, object>();

  const isPlainOrArray = (value: object): boolean => {
    if (Array.isArray(value)) {
      return true;
    }
    const proto = Object.getPrototypeOf(value);
    return proto === Object.prototype || proto === null;
  };

  const trackBuildInfoValue = <T extends object>(target: T): T => {
    const cached = buildInfoNestedProxies.get(target);
    if (cached) {
      return cached as T;
    }
    const proxy = new Proxy(target, {
      get(obj, prop, receiver) {
        const value = Reflect.get(obj, prop, receiver);
        if (typeof value === 'object' && value !== null) {
          const existing = buildInfoNestedProxies.get(value);
          if (existing) {
            return existing;
          }
          if (!buildInfoDirty && isPlainOrArray(value)) {
            return trackBuildInfoValue(value);
          }
        }
        return value;
      },
      set(obj, prop, value, receiver) {
        buildInfoDirty = true;
        return Reflect.set(obj, prop, value, receiver);
      },
      deleteProperty(obj, prop) {
        buildInfoDirty = true;
        return Reflect.deleteProperty(obj, prop);
      },
      defineProperty(obj, prop, attributes) {
        buildInfoDirty = true;
        return Reflect.defineProperty(obj, prop, attributes);
      },
    });
    buildInfoNestedProxies.set(target, proxy);
    return proxy;
  };

  const getBuildInfo = () => {
    if (!workerBuildInfoProxy) {
      workerBuildInfoTarget = { ...(_module.buildInfoExtras ?? {}) };
      workerBuildInfoProxy = trackBuildInfoValue(workerBuildInfoTarget);
    }
    return workerBuildInfoProxy;
  };

  baseContext._module = {
    type: _module.type,
    identifier() {
      return _module.identifier;
    },
    matchResource: _module.matchResource,
    request: _module.request,
    userRequest: _module.userRequest,
    rawRequest: _module.rawRequest,
    get buildInfo() {
      return getBuildInfo();
    },
    set buildInfo(value: Record<string, unknown>) {
      workerBuildInfoTarget = pickCustomBuildInfoFields(value);
      workerBuildInfoProxy = trackBuildInfoValue(workerBuildInfoTarget);
      buildInfoDirty = true;
    },
  } as unknown as NormalModule;

  getDependencies()?.mergeChanges();

  await executeLoaderChain({
    target: baseContext,
    receiver: loaderContext,
    state,
    effects,
    loaderState,
    loaderChainStart,
    loaderChainEnd,
    getDependencies,
    loadLoader: (loaderObject) =>
      loadLoader(loaderObject, undefined as unknown as Compiler),
    readAdditionalData,
    writeAdditionalData: writeWorkerAdditionalData,
  });

  if (buildInfoDirty && workerBuildInfoTarget) {
    effects.buildInfoExtras = workerBuildInfoTarget;
  }

  if (pendingAsync.length > 0) {
    const settled = await Promise.allSettled(pendingAsync);
    if (!effects.error) {
      const rejected = settled.find(
        (result): result is PromiseRejectedResult =>
          result.status === 'rejected',
      );
      if (rejected) {
        effects.error = normalizeExecutionError(rejected.reason);
      }
    }
  }

  if (pendingLogs.length > 0) {
    await channel
      .sendRequest(
        compilerId,
        compilationId,
        RequestType.FlushLogs,
        pendingLogs,
      )
      .catch(() => {});
  }

  const dependencies = getDependencies();
  if (dependencies) {
    state.addedDependencies = dependencies.added;
    state.removedDependencies = dependencies.removed;
  }

  return { state, effects };
}

let initialized = false;

// Tinypool runs only this startup handshake. Loader tasks arrive through MPMC.
export default async function initialize({
  port,
  control,
  parentThreadId: parentId,
}: {
  port: MessagePort;
  control: MessagePort;
  parentThreadId: number;
}): Promise<void> {
  const reused = initialized;
  if (!reused) {
    parentThreadId = parentId;
    parentChannel = new WorkerRpcChannel(port);
    registerJsTaskRunner((task) => executeWorkerLoaders(task), threadId);
    initialized = true;
  } else {
    port.close();
  }
  await new Promise<void>((resolve) => {
    control.on('message', ({ type, id }: { type: string; id?: number }) => {
      if (type === 'initialized') {
        if (reused) control.close();
        else control.unref();
        resolve();
        return;
      }
      if (type === 'subscribe') {
        try {
          getJsTaskSubscription();
          control.postMessage({ id });
        } catch (error) {
          control.postMessage({ id, error: String(error) });
        }
      }
    });
    control.postMessage({ threadId });
  });
}
