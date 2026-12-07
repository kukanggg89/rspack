import assert from 'node:assert/strict';

export default function () {
  assert.equal(this.parallel, true);
  return 'module.exports = "unused-uncloneable-ok";';
}
