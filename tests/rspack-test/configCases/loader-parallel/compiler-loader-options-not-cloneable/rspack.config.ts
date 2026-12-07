import { defineConfig } from '@rspack/cli';
import type { Compiler } from '@rspack/core';

class CaptureCompilerLoaderWarnPlugin {
  apply(compiler: Compiler) {
    const warnings: string[] = [];
    compiler.hooks.infrastructureLog.tap(
      'CaptureCompilerLoaderWarnPlugin',
      (origin, type, args) => {
        if (origin === 'rspack.JsLoaderRspackPlugin' && type === 'warn') {
          warnings.push(args.map(String).join(' '));
          return true;
        }
      },
    );
    compiler.hooks.done.tap('CaptureCompilerLoaderWarnPlugin', () => {
      expect(
        warnings.some(
          (w) =>
            w.includes('options.loader.uncloneableFn') &&
            w.includes('omitted in parallel loader workers'),
        ),
      ).toBe(true);
    });
  }
}

export default defineConfig({
  context: import.meta.dirname,
  target: 'web',
  loader: {
    cloneableValue: 'ok',
    uncloneableFn: () => 'nope',
  },
  module: {
    rules: [
      {
        test: /lib\.js$/,
        use: [
          {
            loader: './loader.mjs',
            parallel: true,
            options: {},
          },
        ],
      },
    ],
  },
  plugins: [new CaptureCompilerLoaderWarnPlugin()],
});
