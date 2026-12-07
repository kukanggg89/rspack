import { isMainThread, threadId } from 'node:worker_threads';

const seenOptionsByIdent = new Map();

export const pitch = function () {
  const ident = this.loaders[this.loaderIndex].ident;
  const opts = this.getOptions();
  const prev = seenOptionsByIdent.get(ident);
  if (prev === undefined) {
    seenOptionsByIdent.set(ident, opts);
  }
  this.data.pitchRecord = {
    isMainThread,
    threadId,
    ident,
    sameRef: prev === undefined ? null : prev === opts,
    label: opts.label,
  };
};

export default function () {
  const ident = this.loaders[this.loaderIndex].ident;
  const opts = this.getOptions();
  const prev = seenOptionsByIdent.get(ident);
  if (prev === undefined) {
    seenOptionsByIdent.set(ident, opts);
  }
  const other = seenOptionsByIdent.get(
    ident === 'cached-ident' ? 'other-ident' : 'cached-ident',
  );
  const normalRecord = {
    isMainThread,
    threadId,
    ident,
    sameRef: prev === undefined ? null : prev === opts,
    distinctFromOtherIdent: other !== undefined ? other !== opts : null,
    label: opts.label,
    nestedValue: opts.nested.value,
  };
  return `module.exports = ${JSON.stringify({ pitch: this.data.pitchRecord, normal: normalRecord })};`;
}
