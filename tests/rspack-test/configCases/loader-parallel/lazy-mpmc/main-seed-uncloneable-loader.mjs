export default function (content) {
  this._module.buildInfo.fn = () => 'unused';
  return content;
}
