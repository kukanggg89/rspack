import { defineConfig } from '@rspack/cli';

export default defineConfig({
  context: import.meta.dirname,
  mode: 'development',
  devtool: 'source-map',
  target: 'web',
  module: {
    rules: [
      {
        test: /unused-uncloneable\.js$/,
        use: [
          {
            loader: './parallel-unused-uncloneable-loader.mjs',
            parallel: true,
            options: {},
          },
          {
            loader: './main-seed-uncloneable-loader.mjs',
          },
        ],
      },
      {
        test: /lazy-api\.js$/,
        use: [
          {
            loader: './lazy-api-loader.mjs',
            parallel: true,
            options: {
              greeting: 'hello-mpmc',
              nested: { n: 2 },
            },
          },
          {
            loader: './main-seed-loader.mjs',
          },
        ],
      },
      {
        test: /diagnostic\.js$/,
        use: [
          {
            loader: './diagnostic-loader.mjs',
            parallel: true,
            options: { tag: 'diag-v8' },
          },
        ],
      },
    ],
  },
  plugins: [
    {
      apply(compiler) {
        const { NormalModule } = compiler.rspack;
        compiler.hooks.finishMake.tap('LazyMpmcTestPlugin', (compilation) => {
          const mod = [...compilation.modules].find(
            (m) =>
              m instanceof NormalModule && m.resource?.endsWith('lazy-api.js'),
          );
          if (!mod) {
            throw new Error('Expected lazy-api.js NormalModule');
          }
          if (mod.buildInfo.seed !== 'from-main') {
            throw new Error(
              `Expected buildInfo.seed to be "from-main", got ${mod.buildInfo.seed}`,
            );
          }
          if (
            typeof mod.buildInfo.workerWritten !== 'number' ||
            mod.buildInfo.workerWritten <= 0
          ) {
            throw new Error(
              `Expected numeric workerWritten > 0, got ${mod.buildInfo.workerWritten}`,
            );
          }
        });
      },
    },
  ],
});
