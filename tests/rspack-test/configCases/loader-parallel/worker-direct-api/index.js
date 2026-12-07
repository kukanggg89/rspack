it('should cache deserialized loader options by ident on worker threads', () => {
  const results = [
    require('./shared.js?1'),
    require('./shared.js?2'),
    require('./shared.js?3'),
    require('./shared.js?4'),
    require('./shared.js?5'),
    require('./shared.js?6'),
    require('./shared.js?7'),
    require('./shared.js?8'),
    require('./shared.js?9'),
    require('./shared.js?10'),
    require('./shared.js?11'),
    require('./shared.js?12'),
    require('./shared.js?13'),
    require('./shared.js?14'),
    require('./shared.js?15'),
    require('./shared.js?16'),
  ];
  const other = require('./other-ident');
  const seenThreads = new Set();
  let cacheHits = 0;

  for (const item of results) {
    for (const stage of [item.pitch, item.normal]) {
      expect(stage.isMainThread).toBe(false);
      expect(stage.threadId).toBeGreaterThan(0);
      expect(stage.ident).toBe('cached-ident');
      expect(stage.label).toBe('cached');
      if (stage.sameRef !== null) {
        expect(stage.sameRef).toBe(true);
        cacheHits++;
      }
      seenThreads.add(stage.threadId);
    }
    expect(item.normal.nestedValue).toBe(42);
    if (item.normal.distinctFromOtherIdent !== null) {
      expect(item.normal.distinctFromOtherIdent).toBe(true);
    }
  }

  // Every query executes pitch and normal (at least 2 tasks per query, 32 tasks total),
  // so at least one worker executes multiple times and observes cached object identity.
  expect(cacheHits).toBeGreaterThan(0);
  expect(seenThreads.size).toBeGreaterThan(0);

  expect(other.normal.isMainThread).toBe(false);
  expect(other.normal.ident).toBe('other-ident');
  expect(other.normal.label).toBe('other');
  expect(other.normal.nestedValue).toBe(99);
  if (other.normal.distinctFromOtherIdent !== null) {
    expect(other.normal.distinctFromOtherIdent).toBe(true);
  }
});

it('should invoke direct Rust resolve, getResolve, and importModule APIs in workers', () => {
  const api = require('./api');
  expect(api.isMainThread).toBe(false);
  expect(api.threadId).toBeGreaterThan(0);
  expect(api.resolvedPath.endsWith('target.js')).toBe(true);
  expect(api.customPromiseResult.endsWith('custom-entry.custom.js')).toBe(true);
  expect(api.customCallbackResult.endsWith('custom-entry.custom.js')).toBe(true);
  expect(api.strPublicPathResult).toBe('/worker-str/icon.txt');
  expect(api.fnPublicPathResult).toBe('/worker-fn/icon.txt');
  expect(api.importError).toContain('worker-import-boom');
});
