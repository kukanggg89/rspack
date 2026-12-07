import { defineConfig } from '@rspack/cli';
import type { Compiler } from '@rspack/core';

class CaptureRuleSetWarnPlugin {
  apply(compiler: Compiler) {
    const warnings: string[] = [];
    compiler.hooks.infrastructureLog.tap(
      'CaptureRuleSetWarnPlugin',
      (origin, type, args) => {
        if (origin === 'rspack.RuleSet' && type === 'warn') {
          warnings.push(args.map(String).join(' '));
          return true;
        }
      },
    );
    compiler.hooks.done.tap('CaptureRuleSetWarnPlugin', () => {
      expect(
        warnings.some(
          (w) =>
            /cannot run with `parallel: true`[\s\S]*options\.nested\.transform/.test(
              w,
            ) && /`parallel`[\s\S]*`false`/.test(w),
        ),
      ).toBe(true);
    });
  }
}

export default defineConfig({
  context: import.meta.dirname,
  module: {
    rules: [
      {
        test: /lib\.js$/,
        use: [
          {
            loader: './loader.mjs',
            parallel: true,
            options: { nested: { transform: (v: string) => v } },
          },
        ],
      },
    ],
  },
  plugins: [new CaptureRuleSetWarnPlugin()],
});
