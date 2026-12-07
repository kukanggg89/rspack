exports.readEval = function () {
  const ns = require("./values?eval");
  const key = "a";
  function inner() {
    eval('var key = "b"');
    return (function () {
      "use strict";
      return ns[key];
    })();
  }
  return [ns[key], inner()];
};

exports.readWith = function () {
  const ns = require("./values?with");
  const key = "a";
  with ({ key: "b" }) {
    return ns[key];
  }
};
