it('should skip unused uncloneable buildInfo in MPMC workers', () => {
  expect(require('./unused-uncloneable')).toBe('unused-uncloneable-ok');
  expect(require('./diagnostic')).toEqual({ tag: 'diag-v8' });
});

it('should provide direct worker fields and lazy main-thread RPCs', () => {
  const result = require('./lazy-api');
  expect(result.isMainThread).toBe(false);
  expect(result.threadId).toBeGreaterThan(0);
  expect(result.parallel).toBe(true);
  expect(result.mode).toBe('development');
  expect(result.sourceMap).toBe(true);
  expect(result.hasRootContext).toBe(true);
  expect(result.hashFunction).toBeTruthy();
  expect(typeof result.envConst).toBe('boolean');
  expect(result.moduleType).toBe('javascript/auto');
  expect(result.moduleIdentifier.endsWith('lazy-api.js')).toBe(true);
  expect(result.moduleRequest.endsWith('lazy-api.js')).toBe(true);
  expect(result.moduleUserRequest.endsWith('lazy-api.js')).toBe(true);
  expect(result.moduleRawRequest).toBe('./lazy-api');
  expect(result.options).toEqual({
    greeting: 'hello-mpmc',
    nested: { n: 2 },
  });
  expect(result.hasTarget).toBe(true);
  expect(result.target).toBe('web');
  expect(result.compilationHashType).toBe('object');
  expect(result.compilationPath).toBe('lazy.js');
  expect(result.seedFromMain).toBe('from-main');
  expect(result.imported).toEqual({ importedValue: 'from-import-module' });
});
