export default function (content) {
  this.callback(null, `${content.trim()}:from-parallel`, null, {
    fromParallel: 'ok',
    nested: [1, 2, 3],
  });
}
