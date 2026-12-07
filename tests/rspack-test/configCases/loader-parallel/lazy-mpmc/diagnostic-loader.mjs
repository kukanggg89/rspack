export default function () {
  this.cacheable(false);
  const { tag } = this.getOptions();
  this.experiments.emitDiagnostic({
    severity: 'warning',
    message: 'lazy-mpmc diagnostic warning',
  });
  return `module.exports = ${JSON.stringify({ tag })};`;
}
