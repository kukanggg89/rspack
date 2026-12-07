import { defineConfig } from '@rspack/cli';

export default defineConfig({
  context: import.meta.dirname,
  mode: 'development',
  output: {
    publicPath: '/default-public/',
    assetModuleFilename: '[name][ext]',
  },
  module: {
    rules: [
      {
        test: /\.txt$/,
        type: 'asset/resource',
      },
      {
        test: /shared\.js$/,
        use: [
          {
            loader: './cache-loader.mjs',
            ident: 'cached-ident',
            parallel: true,
            options: {
              label: 'cached',
              nested: { value: 42 },
            },
          },
        ],
      },
      {
        test: /other-ident\.js$/,
        use: [
          {
            loader: './cache-loader.mjs',
            ident: 'other-ident',
            parallel: true,
            options: {
              label: 'other',
              nested: { value: 99 },
            },
          },
        ],
      },
      {
        test: /api\.js$/,
        use: [
          {
            loader: './api-loader.mjs',
            parallel: true,
            options: {},
          },
        ],
      },
    ],
  },
});
