import value from './lib.js';

it('should omit unserializable compiler.options.loader fields in parallel workers with a warning', () => {
  expect(value).toEqual({
    target: 'web',
    cloneableValue: 'ok',
    hasUncloneable: false,
  });
});
