export default {
  validate(stats) {
    const asset = stats.stats[0].compilation.assets['lazy-emitted.txt'];
    expect(asset).toBeDefined();
    expect(asset.source().toString()).toBe('hello-from-mpmc');
  },
  checkCache({ namespace, cold, restored }) {
    if (namespace !== '|Compilation/modules') return;

    // diagnostic-loader marks diagnostic.js non-cacheable; the other 3 modules are reused.
    expect(cold).toEqual({ hits: 0, misses: 4, reused: 0, stores: 4 });
    expect(restored).toEqual({ hits: 4, misses: 0, reused: 3, stores: 1 });
    return true;
  },
};
