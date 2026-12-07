import * as Icons from "./icons";
import * as VueNs from "./vue";
import * as DestructNs from "./camera?destruct";
import * as ShortNs from "./camera?short";
import * as TdzNs from "./camera?tdz";
import * as SwitchNs from "./camera?switch";
import * as Values from "./values";
import * as ArrayKeyNs from "./camera?array-key";
import * as LongKeyNs from "./camera?long-key";
import { Camera as devOnly, cameraUsed } from "./camera?dev-branch";

const __DEV__ = process.env.NODE_ENV !== "production";
const moduleRequest = "./vue";

it("prunes a branch guarded by a top-level const before marking exports used", () => {
  if (__DEV__ && devOnly()) throw new Error("development only");
  expect(cameraUsed).toBe(false);
});

if (__INLINE_EXPORTS__) {
  it("resolves a module-level request used inside a function", async () => {
    expect(require(moduleRequest).onMounted).toBe((await import(moduleRequest)).onMounted);
  });
}

it("evaluates long constants and only inlines short export values", () => {
  function readExports() {
    return [Values.longString, Values.longNumber, Values.default, Values.matches];
  }
  expect(readExports()).toEqual(["1234567", 1234567, "1234567", true]);
  expect(readExports.toString()).not.toContain("1234567");
  expect(readExports.toString().includes("inlined export .matches")).toBe(__STATS_I__ === 0);
});

const outerKey = "Camera";
function read() {
  return Icons[outerKey];
}

it("narrows computed namespace reads and calls and keeps their keys in the bundle", () => {
  function members() {
    const prefix = "Cam";
    const key = prefix + "era";
    const sub = "sub";
    return [Icons[key], Icons[key](), Icons.sub[key], Icons[prefix + "era"], Icons[sub][key]];
  }
  const [camera, result, nested, composite, chained] = members();
  expect(result).toBe("camera");
  expect(camera()).toBe(result);
  expect(nested()).toBe(result);
  expect(composite).toBe(camera);
  expect(chained).toBe(nested);
  expect(read()).toBe(camera);
  expect(Icons.unusedUsed).toBe(false);
  expect(Icons.sub.unusedUsed).toBe(false);
  expect(members.toString()).toMatch(/\[key\],\s*[\w$]+\[key\]\(\),/);
  expect(members.toString()).toMatch(/\[key\],\s*[\w$]+\[prefix \+ "era"\]/);
  expect(read.toString()).toContain("[outerKey]");
});

const hookKey = "onMounted";
it("keeps runtime membership tests and accepts a missing computed export", () => {
  function membership() {
    const missingKey = "missingHook";
    return [hookKey in VueNs, missingKey in VueNs, VueNs[missingKey]];
  }
  expect(membership()).toEqual([true, false, undefined]);
  expect(membership.toString()).toMatch(/hookKey in [\w$]+, missingKey in [\w$]+/);
  expect(VueNs.unusedUsed).toBe(false);
});

it("keeps computed destructuring keys and their export names", () => {
  function destructure() {
    const destructKey = "Camera";
    const { [destructKey]: Cam } = DestructNs;
    return Cam();
  }
  expect(destructure()).toBe("camera");
  expect(destructure.toString()).toContain("[destructKey]: Cam");
  expect(DestructNs.unusedUsed).toBe(false);
  expect(DestructNs.cameraCanMangle).toBe(false);
});

it("keeps top-level short const keys at their runtime read sites", () => {
  function shortKeys() {
    const { [outerKey]: Cam } = ShortNs;
    return [outerKey in ShortNs, Cam()];
  }
  expect(shortKeys()).toEqual([true, "camera"]);
  expect(shortKeys.toString()).toContain("[outerKey]: Cam");
  expect(shortKeys.toString()).toContain("outerKey in ");
  expect(ShortNs.unusedUsed).toBe(false);
  expect(ShortNs.cameraCanMangle).toBe(false);
});

it("converts primitive keys and keeps the namespace for untracked keys", () => {
  const truth = !false;
  const number = 12345678;
  const nil = null;
  const absent = undefined;
  const letter = truth ? "a" : "b";
  expect([Values[truth], Values[number], Values[nil], Values[absent], Values[`${letter}`]]).toEqual([
    "a", "b", "a", "b", "a"
  ]);
  expect(12345678n in Values).toBe(true);
  expect(Values.unusedUsed).toBe(false);

  const array = ["Camera"];
  expect(ArrayKeyNs[array]()).toBe("camera");
  expect(ArrayKeyNs.unusedUsed).toBe(true);

  const sixtyFour = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
  const tooLong = sixtyFour + sixtyFour + sixtyFour + sixtyFour + "x";
  expect(tooLong in LongKeyNs).toBe(false);
  expect(LongKeyNs.unusedUsed).toBe(true);
});

it("narrows awaited imports through bindings, static prefixes and direct accesses", async () => {
  const key = "Camera";
  const ns = await import("./camera?import");
  expect(typeof ns[key]).toBe("function");
  expect(ns[key]()).toBe("camera");
  expect(ns.unusedUsed).toBe(false);

  const direct = (await import("./camera?direct-import"))[key];
  expect(direct()).toBe("camera");
  expect((await import("./camera?direct-import")).unusedUsed).toBe(false);

  const grouped = await import("./icons?import");
  expect(grouped.sub[key]()).toBe("camera");
  expect((await import("./icons?import")).sub[key]()).toBe("camera");

  const membership = await import("./camera?import-in");
  expect(key in membership).toBe(true);
  expect(membership.unusedUsed).toBe(false);

  const { [key]: camera, unusedUsed } = await import("./camera?import-pattern");
  expect(camera()).toBe("camera");
  expect(unusedUsed).toBe(false);

  const then = "then";
  expect(await import("./camera?promise")[then](m => m.Camera())).toBe("camera");
});

it("narrows require results through bindings and direct accesses", () => {
  const key = "Camera";
  const cjs = require("./camera?require");
  expect(typeof cjs[key]).toBe("function");
  expect(cjs[key]()).toBe("camera");
  expect(cjs.unusedUsed).toBe(false);
  const direct = require("./camera?direct-require")[key];
  expect(direct()).toBe("camera");
  expect(require("./camera?direct-require").unusedUsed).toBe(false);

  const grouped = require("./icons?require");
  expect(grouped.sub[key]()).toBe("camera");

  const membership = require("./camera?require-in");
  expect(key in membership).toBe(true);
  expect(membership.unusedUsed).toBe(false);

  const { [key]: camera, unusedUsed } = require("./camera?require-pattern");
  expect(camera()).toBe("camera");
  expect(unusedUsed).toBe(false);
});

it("evaluates keys in the temporal dead zone at runtime", () => {
  function beforeDeclaration() {
    const value = TdzNs[tdzKey];
    const tdzKey = "Camera";
    return value;
  }
  function beforeCondition() {
    if (flag ?? true) return;
    const flag = null;
  }
  function fromCase(start) {
    switch (start) {
      case 0:
        const switchKey = "Camera";
      case 1:
        return SwitchNs[switchKey];
    }
  }
  expect(beforeDeclaration).toThrow(ReferenceError);
  expect(beforeCondition).toThrow(ReferenceError);
  expect(TdzNs.unusedUsed).toBe(false);
  expect(fromCase(0)()).toBe("camera");
  expect(() => fromCase(1)).toThrow(ReferenceError);
  expect(SwitchNs.unusedUsed).toBe(false);
});

it("respects dynamic scope and leaves normal constant evaluation alone", () => {
  const { readEval, readWith } = require("./sloppy.cjs");
  expect(readEval()).toEqual(["a", "b"]);
  expect(readWith()).toBe("b");
  function branch() {
    const flag = true;
    if (flag) return 1;
    return 2;
  }
  expect(branch()).toBe(1);
  expect(branch.toString()).toContain("if (flag)");
});
