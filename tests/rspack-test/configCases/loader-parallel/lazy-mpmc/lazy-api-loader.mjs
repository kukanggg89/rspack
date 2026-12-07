import { isMainThread, threadId } from 'node:worker_threads';

export default async function () {
  const options = this.getOptions();
  const imported = await this.importModule('./imported.js');
  const seedFromMain = this._module.buildInfo.seed;
  this._module.buildInfo.workerWritten = threadId;

  this.emitFile('lazy-emitted.txt', 'hello-from-mpmc');

  const payload = {
    isMainThread,
    threadId,
    parallel: this.parallel,
    mode: this.mode,
    sourceMap: this.sourceMap,
    hasRootContext: Boolean(this.rootContext),
    hashFunction: this._compilation.outputOptions.hashFunction,
    envConst: this._compilation.options.output.environment.const,
    moduleType: this._module.type,
    moduleIdentifier: this._module.identifier(),
    moduleRequest: this._module.request,
    moduleUserRequest: this._module.userRequest,
    moduleRawRequest: this._module.rawRequest,
    options,
    hasTarget: 'target' in this,
    target: this.target,
    compilationHashType: typeof this._compilation.hash,
    compilationPath: this._compilation.getPath('[name].js', {
      chunk: { name: 'lazy' },
    }),
    seedFromMain,
    imported,
  };

  return `module.exports = ${JSON.stringify(payload)};`;
}
