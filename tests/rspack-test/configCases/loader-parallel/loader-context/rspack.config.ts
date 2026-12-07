import { defineConfig } from '@rspack/cli';
import type { Compiler } from '@rspack/core';

export default defineConfig({
  module: {
    rules: [
      {
        test: /resource\.js$/,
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
  plugins: [
    (compiler: Compiler) => {
      compiler.hooks.compilation.tap('ParallelLoaderLogHook', (compilation) => {
        compilation.hooks.log.tap('ParallelLoaderLogHook', (name, entry) => {
          if (name.endsWith('/child')) {
            entry.args.push('via-hook');
          }
          if (name.endsWith('/blocked')) {
            return true;
          }
        });
      });
    },
  ],
});
