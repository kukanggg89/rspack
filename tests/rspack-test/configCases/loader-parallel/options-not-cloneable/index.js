import value from './lib.js';

it('should downgrade uncloneable options from parallel to false and run on main thread', () => {
  expect(value).toEqual({
    parallel: false,
    isMainThread: true,
    transformed: 'ok',
  });
});
