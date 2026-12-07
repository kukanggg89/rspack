import assert from 'node:assert/strict';
import { isMainThread, threadId } from 'node:worker_threads';

export default async function () {
  assert.equal(isMainThread, false);
  assert.ok(threadId > 0);

  // 1. Direct Rust Resolver: this.resolve (success + request metadata + missing dependency)
  const resolved = await new Promise((resolve, reject) => {
    this.resolve(this.context, './target', (err, result, req) => {
      if (err) reject(err);
      else resolve({ result, req });
    });
  });
  assert.ok(resolved.result.endsWith('target.js'));
  assert.ok(resolved.req.path.endsWith('target.js'));
  assert.ok(this.getDependencies().some((dep) => dep.endsWith('target.js')));

  const resolveError = await new Promise((resolve) => {
    this.resolve(this.context, './does-not-exist', (err, result) => {
      resolve({ message: err?.message, result });
    });
  });
  assert.ok(typeof resolveError.message === 'string' && resolveError.message.length > 0);
  assert.ok(
    this.getMissingDependencies().some((dep) => dep.includes('does-not-exist')),
  );

  // 2. Direct Rust Resolver: this.getResolve (Promise & callback forms)
  const customResolve = this.getResolve({ extensions: ['.custom.js'] });
  const customPromiseResult = await customResolve(this.context, './custom-entry');
  assert.ok(customPromiseResult.endsWith('custom-entry.custom.js'));

  const customCallbackResult = await new Promise((resolve, reject) => {
    customResolve(this.context, './custom-entry', (err, result, req) => {
      if (err) reject(err);
      else resolve({ result, req });
    });
  });
  assert.ok(customCallbackResult.result.endsWith('custom-entry.custom.js'));
  assert.ok(customCallbackResult.req.path.endsWith('custom-entry.custom.js'));

  // 3. Direct Rust importModule with string and function publicPath, plus execution error
  const strPublicPathResult = await this.importModule('./icon.txt', {
    publicPath: '/worker-str/',
  });
  const fnPublicPathResult = await this.importModule('./icon.txt', {
    publicPath: () => '/worker-fn/',
  });

  let importError = '';
  try {
    await this.importModule('./throws-import-child.js');
  } catch (err) {
    importError = err instanceof Error ? err.message : String(err);
  }
  assert.ok(importError.length > 0);

  return `module.exports = ${JSON.stringify({
    isMainThread,
    threadId,
    resolvedPath: resolved.result,
    customPromiseResult,
    customCallbackResult: customCallbackResult.result,
    strPublicPathResult,
    fnPublicPathResult,
    importError,
  })};`;
}
